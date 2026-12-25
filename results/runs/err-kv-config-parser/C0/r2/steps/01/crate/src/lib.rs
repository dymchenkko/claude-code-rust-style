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
//! - Blank lines and lines whose first non-space character is `#` are ignored.
//! - `[section]` starts a section. Section names follow the same rules as keys.
//!   Spaces just inside the brackets are trimmed.
//! - `key = value` sets a value. Spaces around the key and value are trimmed; the value is
//!   the rest of the line (it may contain `=` and may be empty).
//! - Keys contain only ASCII letters, digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`.
//!
//! ```
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n").unwrap();
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//!
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert_eq!(err.kind(), kvconf::ErrorKind::DuplicateKey);
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: HashMap<String, String>,
}

impl Config {
    /// Returns the value for a full key (`key` at top level, `section.key` inside a section).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Returns the number of keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the configuration contains no keys.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The kind of problem found while parsing.
///
/// New variants may be added in future minor releases, so `match` on this enum needs a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key (including its section prefix) was set more than once.
    DuplicateKey,
    /// The line is not blank, a comment, a section header or a `key = value` pair.
    InvalidLine,
    /// The key in a `key = value` line is empty or contains characters other than
    /// ASCII letters, digits, `_` and `-`.
    InvalidKey,
    /// The name in a `[section]` header is empty or contains characters other than
    /// ASCII letters, digits, `_` and `-`.
    InvalidSectionName,
    /// A line starts with `[` but has no closing `]`.
    UnterminatedSection,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorKind::DuplicateKey => "duplicate key",
            ErrorKind::InvalidLine => "invalid line",
            ErrorKind::InvalidKey => "empty or invalid key",
            ErrorKind::InvalidSectionName => "empty or invalid section name",
            ErrorKind::UnterminatedSection => "unterminated section header",
        })
    }
}

/// Error returned by [`parse_config`] when the input is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    line: usize,
    kind: ErrorKind,
}

impl ParseError {
    /// The 1-based line number where the problem was found.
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

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Parses configuration text.
///
/// Parsing stops at the first problem; the returned [`ParseError`] reports its 1-based line
/// number and [`ErrorKind`]. Both `\n` and `\r\n` line endings are accepted.
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut entries = HashMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.lines().enumerate() {
        let err = |kind| ParseError {
            line: index + 1,
            kind,
        };
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some(inner) = rest.strip_suffix(']') else {
                return Err(err(if rest.contains(']') {
                    ErrorKind::InvalidLine // text after the closing bracket
                } else {
                    ErrorKind::UnterminatedSection
                }));
            };
            let name = inner.trim();
            if !is_valid_name(name) {
                return Err(err(ErrorKind::InvalidSectionName));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(err(ErrorKind::InvalidLine));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(err(ErrorKind::InvalidKey));
        }
        let full_key = match section {
            Some(s) => format!("{s}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(err(ErrorKind::DuplicateKey));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fails(text: &str) -> (usize, ErrorKind) {
        let e = parse_config(text).unwrap_err();
        (e.line(), e.kind())
    }

    #[test]
    fn parses_example() {
        let c = parse_config("# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n")
            .unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.get("name"), Some("demo"));
        assert_eq!(c.get("server.host"), Some("127.0.0.1"));
        assert_eq!(c.get("server.port"), Some("8080"));
        assert_eq!(c.get("port"), None);
    }

    #[test]
    fn empty_input() {
        let c = parse_config("").unwrap();
        assert!(c.is_empty());
        assert_eq!(c.len(), 0);
        assert!(parse_config("\n   \n  # x\n").unwrap().is_empty());
    }

    #[test]
    fn trimming_empty_values_and_equals_in_value() {
        let c = parse_config("  a   =   x y  \nb =\nc = k=v\n\t[ s ]\n  d=1").unwrap();
        assert_eq!(c.get("a"), Some("x y"));
        assert_eq!(c.get("b"), Some(""));
        assert_eq!(c.get("c"), Some("k=v"));
        assert_eq!(c.get("s.d"), Some("1"));
    }

    #[test]
    fn indented_comment_and_hash_in_value() {
        let c = parse_config("   # comment\na = x # not a comment\n").unwrap();
        assert_eq!(c.get("a"), Some("x # not a comment"));
    }

    #[test]
    fn crlf_line_endings() {
        let c = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(c.get("a"), Some("1"));
        assert_eq!(c.get("s.b"), Some("2"));
    }

    #[test]
    fn key_characters() {
        let c = parse_config("Az_09-x = 1").unwrap();
        assert_eq!(c.get("Az_09-x"), Some("1"));
    }

    #[test]
    fn same_key_in_different_sections() {
        let c = parse_config("port = 1\n[a]\nport = 2\n[b]\nport = 3\n").unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.get("a.port"), Some("2"));
        assert_eq!(c.get("b.port"), Some("3"));
    }

    #[test]
    fn reopening_a_section_is_allowed() {
        let c = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
        assert_eq!(c.get("a.x"), Some("1"));
        assert_eq!(c.get("a.y"), Some("2"));
    }

    #[test]
    fn duplicate_key() {
        assert_eq!(fails("a = 1\na = 2\n"), (2, ErrorKind::DuplicateKey));
        assert_eq!(
            fails("[s]\nk = 1\n[t]\n[s]\nk = 2\n"),
            (5, ErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn invalid_line() {
        assert_eq!(fails("a = 1\njust text\n"), (2, ErrorKind::InvalidLine));
        assert_eq!(fails("[s] trailing\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn invalid_key() {
        assert_eq!(fails("= v"), (1, ErrorKind::InvalidKey));
        assert_eq!(fails("\n  =\n"), (2, ErrorKind::InvalidKey));
        assert_eq!(fails("a b = v"), (1, ErrorKind::InvalidKey));
        assert_eq!(fails("a.b = v"), (1, ErrorKind::InvalidKey));
        assert_eq!(fails("ключ = v"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn invalid_section_name() {
        assert_eq!(fails("[]"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(fails("[  ]"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(fails("[a.b]"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(fails("[a b]"), (1, ErrorKind::InvalidSectionName));
    }

    #[test]
    fn unterminated_section() {
        assert_eq!(
            fails("a = 1\n\n[server\n"),
            (3, ErrorKind::UnterminatedSection)
        );
    }

    #[test]
    fn first_error_wins() {
        assert_eq!(fails("ok = 1\nbad\n[open\n"), (2, ErrorKind::InvalidLine));
    }

    #[test]
    fn error_display_and_trait() {
        let e = parse_config("x\n").unwrap_err();
        assert_eq!(e.to_string(), "line 1: invalid line");
        let boxed: Box<dyn Error> = Box::new(e);
        assert!(boxed.source().is_none());
    }
}
