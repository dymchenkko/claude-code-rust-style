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
//! - Blank lines and lines whose first non-whitespace character is `#` are
//!   ignored.
//! - `[section]` starts a section. Section names use the same characters as
//!   keys.
//! - `key = value` sets a value. Whitespace around the key and the value is
//!   trimmed. The value is the rest of the line and may be empty.
//! - Keys contain only ASCII letters, digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`.
//!
//! # Example
//!
//! ```
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n")?;
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! # Ok::<(), kvconf::ParseError>(())
//! ```
//!
//! Errors report the 1-based line number and the kind of problem:
//!
//! ```
//! use kvconf::ErrorKind;
//!
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert_eq!(err.kind(), ErrorKind::DuplicateKey);
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: BTreeMap<String, String>,
}

impl Config {
    /// Returns the value for `key`, or `None` if it is not set.
    ///
    /// Keys inside a section are looked up by their full name, e.g.
    /// `"server.port"`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Returns the number of keys in the configuration.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the configuration contains no keys.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns an iterator over `(full_key, value)` pairs, sorted by key.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// The kind of problem found while parsing.
///
/// New variants may be added in future versions, so matches on this type must
/// include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key (including its section prefix) was set twice.
    DuplicateKey,
    /// The key in a `key = value` line is empty or contains characters other
    /// than ASCII letters, digits, `_` and `-`.
    InvalidKey,
    /// The name in a `[section]` header is empty or contains characters other
    /// than ASCII letters, digits, `_` and `-`.
    InvalidSectionName,
    /// A section header starts with `[` but has no closing `]`.
    UnterminatedSection,
    /// The line is not a comment, a section header or a `key = value` pair.
    /// This includes text after the closing `]` of a section header.
    InvalidLine,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            ErrorKind::DuplicateKey => "duplicate key",
            ErrorKind::InvalidKey => "empty or invalid key",
            ErrorKind::InvalidSectionName => "empty or invalid section name",
            ErrorKind::UnterminatedSection => "unterminated section header",
            ErrorKind::InvalidLine => "invalid line",
        };
        f.write_str(message)
    }
}

/// An error returned by [`parse_config`] when the input is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    line: usize,
    kind: ErrorKind,
}

impl ParseError {
    /// Returns the 1-based number of the line where the problem was found.
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns the kind of problem.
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

/// Parses configuration text into a [`Config`].
///
/// Parsing stops at the first invalid line.
///
/// # Errors
///
/// Returns a [`ParseError`] carrying the 1-based line number and the
/// [`ErrorKind`] of the first problem found.
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut entries = BTreeMap::new();
    let mut section: Option<&str> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let error = |kind| ParseError {
            line: line_number,
            kind,
        };
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let (name, trailing) = rest
                .split_once(']')
                .ok_or_else(|| error(ErrorKind::UnterminatedSection))?;
            if !trailing.trim().is_empty() {
                return Err(error(ErrorKind::InvalidLine));
            }
            let name = name.trim();
            if !is_valid_name(name) {
                return Err(error(ErrorKind::InvalidSectionName));
            }
            section = Some(name);
            continue;
        }

        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| error(ErrorKind::InvalidLine))?;
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(error(ErrorKind::InvalidKey));
        }
        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(error(ErrorKind::DuplicateKey));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

/// Returns `true` if `name` is a non-empty string of ASCII letters, digits,
/// `_` and `-`.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_err(text: &str) -> (usize, ErrorKind) {
        let err = parse_config(text).expect_err("expected a parse error");
        (err.line(), err.kind())
    }

    #[test]
    fn parses_example_from_spec() {
        let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
        let config = parse_config(text).unwrap();
        assert_eq!(config.len(), 3);
        assert_eq!(config.get("name"), Some("demo"));
        assert_eq!(config.get("server.host"), Some("127.0.0.1"));
        assert_eq!(config.get("server.port"), Some("8080"));
        assert_eq!(config.get("port"), None);
    }

    #[test]
    fn empty_input_yields_empty_config() {
        let config = parse_config("").unwrap();
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
    }

    #[test]
    fn ignores_blank_and_comment_lines() {
        let config = parse_config("\n   \n  # indented comment\n#x = 1\na = 1\n").unwrap();
        assert_eq!(config.len(), 1);
        assert_eq!(config.get("a"), Some("1"));
    }

    #[test]
    fn trims_key_and_value() {
        let config = parse_config("   key   =   some value  \n").unwrap();
        assert_eq!(config.get("key"), Some("some value"));
    }

    #[test]
    fn value_may_be_empty() {
        let config = parse_config("a =\nb =   \n").unwrap();
        assert_eq!(config.get("a"), Some(""));
        assert_eq!(config.get("b"), Some(""));
    }

    #[test]
    fn value_is_rest_of_line() {
        let config = parse_config("url = http://x/?a=b # not a comment\n").unwrap();
        assert_eq!(config.get("url"), Some("http://x/?a=b # not a comment"));
    }

    #[test]
    fn accepts_all_key_characters() {
        let config = parse_config("[S_1-x]\nAz09_- = v\n").unwrap();
        assert_eq!(config.get("S_1-x.Az09_-"), Some("v"));
    }

    #[test]
    fn same_key_in_different_sections_is_allowed() {
        let config = parse_config("port = 1\n[a]\nport = 2\n[b]\nport = 3\n").unwrap();
        assert_eq!(config.len(), 3);
        assert_eq!(config.get("port"), Some("1"));
        assert_eq!(config.get("a.port"), Some("2"));
        assert_eq!(config.get("b.port"), Some("3"));
    }

    #[test]
    fn reopening_a_section_is_allowed() {
        let config = parse_config("[a]\nx = 1\n[b]\ny = 2\n[a]\nz = 3\n").unwrap();
        assert_eq!(config.get("a.z"), Some("3"));
    }

    #[test]
    fn handles_crlf_line_endings() {
        let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(config.get("a"), Some("1"));
        assert_eq!(config.get("s.b"), Some("2"));
    }

    #[test]
    fn iter_returns_sorted_entries() {
        let config = parse_config("b = 2\na = 1\n").unwrap();
        let entries: Vec<_> = config.iter().collect();
        assert_eq!(entries, vec![("a", "1"), ("b", "2")]);
    }

    #[test]
    fn rejects_duplicate_key() {
        assert_eq!(parse_err("a = 1\n\na = 2\n"), (3, ErrorKind::DuplicateKey));
    }

    #[test]
    fn rejects_duplicate_key_across_reopened_section() {
        assert_eq!(
            parse_err("[s]\na = 1\n[t]\n[s]\na = 2\n"),
            (5, ErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn rejects_line_without_equals() {
        assert_eq!(parse_err("a = 1\njust text\n"), (2, ErrorKind::InvalidLine));
    }

    #[test]
    fn rejects_empty_key() {
        assert_eq!(parse_err("= value\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(parse_err("   = value\n"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn rejects_invalid_key_characters() {
        assert_eq!(parse_err("a b = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(parse_err("ké = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(parse_err("a.b = 1\n"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn rejects_unterminated_section() {
        assert_eq!(
            parse_err("a = 1\n[server\nb = 2\n"),
            (2, ErrorKind::UnterminatedSection)
        );
    }

    #[test]
    fn rejects_invalid_section_name() {
        assert_eq!(parse_err("[]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(parse_err("[a b]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(parse_err("[a.b]\n"), (1, ErrorKind::InvalidSectionName));
    }

    #[test]
    fn rejects_text_after_section_header() {
        assert_eq!(parse_err("[a] b\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn reports_first_error_only() {
        assert_eq!(
            parse_err("ok = 1\nbad\n[unterminated\n"),
            (2, ErrorKind::InvalidLine)
        );
    }

    #[test]
    fn error_display_includes_line_and_kind() {
        let err = parse_config("x\n").unwrap_err();
        assert_eq!(err.to_string(), "line 1: invalid line");
    }

    #[test]
    fn error_implements_std_error() {
        fn assert_error<E: Error + Send + Sync + 'static>() {}
        assert_error::<ParseError>();
    }
}
