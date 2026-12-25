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
//! - Blank lines and lines whose first non-whitespace character is `#` are ignored.
//! - `[section]` starts a section. Whitespace inside the brackets and after the closing
//!   `]` is ignored. Section names follow the same rules as keys.
//! - `key = value` sets a value. Whitespace around the key and value is trimmed. The value
//!   is the rest of the line (it may contain `=` or `#`) and may be empty.
//! - Keys contain only ASCII letters, digits, `_` and `-`, and must not be empty.
//! - Inside a section, a key is stored as `section.key`.
//!
//! ```
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n").unwrap();
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! ```
//!
//! Errors report the 1-based line number and the kind of problem:
//!
//! ```
//! use kvconf::{parse_config, ErrorKind};
//!
//! let err = parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert_eq!(err.kind(), ErrorKind::DuplicateKey);
//! ```

#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    values: BTreeMap<String, String>,
}

impl Config {
    /// Returns the value for `key`, if present.
    ///
    /// Keys defined inside a section are looked up as `section.key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Returns the number of keys.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns `true` if the configuration contains no keys.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Iterates over `(key, value)` pairs in ascending key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// The kind of problem found while parsing.
///
/// New variants may be added in future releases, so match with a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key (including its section prefix) was set more than once.
    DuplicateKey,
    /// A key was empty or contained characters other than ASCII letters, digits, `_`, `-`.
    InvalidKey,
    /// A section name was empty or contained characters not allowed in keys.
    InvalidSectionName,
    /// A `[` section header had no closing `]`.
    UnterminatedSection,
    /// The line is not a comment, a section header, or a `key = value` pair
    /// (including text after a section header's closing `]`).
    InvalidLine,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorKind::DuplicateKey => "duplicate key",
            ErrorKind::InvalidKey => "invalid key",
            ErrorKind::InvalidSectionName => "invalid section name",
            ErrorKind::UnterminatedSection => "unterminated section header",
            ErrorKind::InvalidLine => "invalid line",
        })
    }
}

/// An error returned by [`parse_config`] when the input is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    line: usize,
    kind: ErrorKind,
}

impl ParseError {
    /// The 1-based line number on which the problem was found.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.kind)
    }
}

impl Error for ParseError {}

/// Parses configuration text.
///
/// Parsing stops at the first invalid line, whose number and problem are reported in the
/// returned [`ParseError`]. Both `\n` and `\r\n` line endings are accepted.
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut values = BTreeMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.lines().enumerate() {
        let err = |kind| ParseError { line: index + 1, kind };
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let (name, after) = rest
                .split_once(']')
                .ok_or(err(ErrorKind::UnterminatedSection))?;
            let name = name.trim();
            if !is_valid_key(name) {
                return Err(err(ErrorKind::InvalidSectionName));
            }
            if !after.trim().is_empty() {
                return Err(err(ErrorKind::InvalidLine));
            }
            section = Some(name);
            continue;
        }

        let (key, value) = line.split_once('=').ok_or(err(ErrorKind::InvalidLine))?;
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(err(ErrorKind::InvalidKey));
        }
        let full_key = match section {
            Some(s) => format!("{s}.{key}"),
            None => key.to_owned(),
        };
        if values.contains_key(&full_key) {
            return Err(err(ErrorKind::DuplicateKey));
        }
        values.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { values })
}

fn is_valid_key(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err_of(text: &str) -> (usize, ErrorKind) {
        let e = parse_config(text).unwrap_err();
        (e.line(), e.kind())
    }

    #[test]
    fn parses_example() {
        let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
        let c = parse_config(text).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.get("name"), Some("demo"));
        assert_eq!(c.get("server.host"), Some("127.0.0.1"));
        assert_eq!(c.get("server.port"), Some("8080"));
        assert_eq!(c.get("port"), None);
        assert_eq!(c.get("host"), None);
    }

    #[test]
    fn empty_input() {
        let c = parse_config("").unwrap();
        assert!(c.is_empty());
        assert_eq!(c.len(), 0);
        assert!(parse_config("\n  \n# only comments\n   # indented\n").unwrap().is_empty());
    }

    #[test]
    fn trims_and_keeps_rest_of_line() {
        let c = parse_config("  key-1_A   =   a = b # not a comment  \nempty =\nblank =   \n")
            .unwrap();
        assert_eq!(c.get("key-1_A"), Some("a = b # not a comment"));
        assert_eq!(c.get("empty"), Some(""));
        assert_eq!(c.get("blank"), Some(""));
    }

    #[test]
    fn section_whitespace_and_crlf() {
        let c = parse_config("[ db ]  \r\nurl=x\r\n").unwrap();
        assert_eq!(c.get("db.url"), Some("x"));
    }

    #[test]
    fn same_key_in_different_sections() {
        let c = parse_config("port = 1\n[a]\nport = 2\n[b]\nport = 3\n").unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.get("port"), Some("1"));
        assert_eq!(c.get("a.port"), Some("2"));
        assert_eq!(c.get("b.port"), Some("3"));
    }

    #[test]
    fn reopened_section_merges_and_detects_duplicates() {
        let c = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
        assert_eq!(c.get("a.x"), Some("1"));
        assert_eq!(c.get("a.y"), Some("2"));
        assert_eq!(err_of("[a]\nx = 1\n[b]\n[a]\nx = 2\n"), (5, ErrorKind::DuplicateKey));
    }

    #[test]
    fn duplicate_key() {
        assert_eq!(err_of("a = 1\n\na = 2\n"), (3, ErrorKind::DuplicateKey));
        assert_eq!(err_of("[s]\na = 1\na = 1\n"), (3, ErrorKind::DuplicateKey));
    }

    #[test]
    fn invalid_line() {
        assert_eq!(err_of("ok = 1\njust text\n"), (2, ErrorKind::InvalidLine));
        assert_eq!(err_of("[s] trailing\n"), (1, ErrorKind::InvalidLine));
        assert_eq!(err_of("]\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn invalid_key() {
        assert_eq!(err_of("= value\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("\n  = \n"), (2, ErrorKind::InvalidKey));
        assert_eq!(err_of("my key = v\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("a.b = v\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("ключ = v\n"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn invalid_section_name() {
        assert_eq!(err_of("[]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(err_of("x = 1\n[a b]\n"), (2, ErrorKind::InvalidSectionName));
        assert_eq!(err_of("[a.b]\n"), (1, ErrorKind::InvalidSectionName));
    }

    #[test]
    fn unterminated_section() {
        assert_eq!(err_of("a = 1\n[server\nport = 1\n"), (2, ErrorKind::UnterminatedSection));
        assert_eq!(err_of("["), (1, ErrorKind::UnterminatedSection));
    }

    #[test]
    fn reports_first_error() {
        assert_eq!(err_of("bad\n[\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn error_display_and_trait() {
        let e = parse_config("x\n").unwrap_err();
        assert_eq!(e.to_string(), "line 1: invalid line");
        let boxed: Box<dyn Error + Send + Sync> = Box::new(e);
        assert!(boxed.source().is_none());
    }

    #[test]
    fn iter_is_sorted() {
        let c = parse_config("b = 2\na = 1\n[s]\nc = 3\n").unwrap();
        let pairs: Vec<_> = c.iter().collect();
        assert_eq!(pairs, [("a", "1"), ("b", "2"), ("s.c", "3")]);
    }
}
