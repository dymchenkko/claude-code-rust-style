//! Parses a small INI-like configuration format into a key/value map.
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
//! - `[section]` starts a section. Whitespace inside the brackets is trimmed, and
//!   section names follow the same rules as keys.
//! - `key = value` sets a value. The line is split at the first `=`; whitespace around
//!   the key and the value is trimmed. The value is the rest of the line and may be
//!   empty or contain further `=` or `#` characters.
//! - Keys (and section names) are non-empty and consist only of ASCII letters,
//!   digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`. Keys before the first section
//!   header are stored as-is. A section may be opened more than once.
//! - Line endings may be `\n` or `\r\n`.
//!
//! Any violation is reported as a [`ParseError`] carrying the 1-based line number and
//! the kind of problem. Parsing stops at the first error.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), kvconf::ParseError> {
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n")?;
//!
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! # Ok(())
//! # }
//! ```
//!
//! Reporting an error to a user:
//!
//! ```
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//!
//! assert_eq!(err.line(), 2);
//! assert!(err.is_duplicate_key());
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;

/// A parsed configuration: a map from full keys to their string values.
///
/// Obtain one via [`parse_config`]. Keys inside a section are stored as
/// `section.key`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    values: HashMap<String, String>,
}

impl Config {
    /// Creates an empty configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the value stored under the full `key`, if present.
    ///
    /// Keys inside a section are looked up as `section.key`.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("[server]\nport = 8080").unwrap();
    ///
    /// assert_eq!(config.get("server.port"), Some("8080"));
    /// assert_eq!(config.get("port"), None);
    /// ```
    #[must_use]
    pub fn get(&self, key: impl AsRef<str>) -> Option<&str> {
        self.values.get(key.as_ref()).map(String::as_str)
    }

    /// Returns the number of keys in the configuration.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns `true` if the configuration contains no keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Parses configuration `text` into a [`Config`].
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), kvconf::ParseError> {
/// let config = kvconf::parse_config("# comment\nname = demo\n")?;
/// assert_eq!(config.get("name"), Some("demo"));
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] for the first invalid line, where a line is invalid if
///
/// - it sets a full key that was already set ([`ParseError::is_duplicate_key`]),
/// - its key or section name is empty or contains disallowed characters
///   ([`ParseError::is_invalid_key`]),
/// - it starts a section header with `[` but has no closing `]`
///   ([`ParseError::is_unterminated_section`]),
/// - it is neither blank, a comment, a section header nor a `key = value` pair,
///   including a section header followed by extra text ([`ParseError::is_malformed_line`]).
pub fn parse_config(text: impl AsRef<str>) -> Result<Config, ParseError> {
    let mut values = HashMap::new();
    let mut section: Option<String> = None;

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
            if !is_valid_key(name) {
                return Err(ParseError::new(line_no, ErrorKind::InvalidKey));
            }
            section = Some(name.to_owned());
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::new(line_no, ErrorKind::MalformedLine));
        };
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(ParseError::new(line_no, ErrorKind::InvalidKey));
        }

        let full_key = match &section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if values.contains_key(&full_key) {
            return Err(ParseError::new(line_no, ErrorKind::DuplicateKey));
        }
        values.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { values })
}

/// Returns whether `key` is a non-empty run of ASCII letters, digits, `_` and `-`.
fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The kinds of problem a [`ParseError`] can describe.
///
/// Kept private so new kinds can be added without breaking callers; callers query
/// the kind through the `is_*` methods on [`ParseError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateKey,
    InvalidKey,
    UnterminatedSection,
    MalformedLine,
}

/// Error returned by [`parse_config`] when the input text is invalid.
///
/// Carries the 1-based [line number](ParseError::line) of the offending line and the
/// kind of problem, queried via the `is_*` methods. Further kinds may be added in the
/// future, so callers should not assume exactly one of the current `is_*` methods
/// returns `true`.
///
/// # Examples
///
/// ```
/// let err = kvconf::parse_config("ok = 1\n[server\n").unwrap_err();
///
/// assert_eq!(err.line(), 2);
/// assert!(err.is_unterminated_section());
/// assert_eq!(err.to_string(), "line 2: unterminated section header");
/// ```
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

    /// Returns the 1-based number of the line that caused the error.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns `true` if the line sets a full key that was already set earlier.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns `true` if a key or section name is empty or has disallowed characters.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section header starting with `[` lacks its closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if the line is not a comment, section header or `key = value` pair.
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
            ErrorKind::MalformedLine => "expected a comment, `[section]` or `key = value`",
        };
        write!(f, "line {}: {what}", self.line)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}

// Callers may hold configs and errors across threads and `.await` points.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Config>();
    assert_send_sync::<ParseError>();
};
