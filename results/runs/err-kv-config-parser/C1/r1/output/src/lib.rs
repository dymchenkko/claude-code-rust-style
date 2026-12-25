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
//! - Blank lines and lines whose first non-whitespace character is `#` are
//!   ignored.
//! - `[section]` starts a section. Section names follow the same rules as keys.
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
//! Invalid input yields a [`ParseError`] carrying the 1-based line number and
//! an [`ErrorKind`]:
//!
//! ```
//! use kvconf::ErrorKind;
//!
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert_eq!(err.kind(), ErrorKind::DuplicateKey);
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// A parsed configuration: a map from full keys (`key` or `section.key`) to
/// values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    values: HashMap<String, String>,
}

impl Config {
    /// Returns the value for the full `key`, such as `"name"` or
    /// `"server.port"`, or `None` if it is not set.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Returns the number of keys in the configuration.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Returns `true` if the configuration contains no keys.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// The kind of problem found while parsing.
///
/// New variants may be added in future releases, so match with a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key was set more than once.
    DuplicateKey,
    /// The key of a `key = value` line was empty or contained characters
    /// other than ASCII letters, digits, `_` and `-`.
    InvalidKey,
    /// The name in a `[section]` header was empty or contained characters
    /// other than ASCII letters, digits, `_` and `-`.
    InvalidSectionName,
    /// A line started with `[` but had no closing `]`.
    UnterminatedSection,
    /// A line was not a blank line, comment, section header or `key = value`
    /// pair.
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

/// Parses configuration `text` into a [`Config`].
///
/// Both `\n` and `\r\n` line endings are accepted.
///
/// # Errors
///
/// Returns a [`ParseError`] for the first invalid line, with its 1-based line
/// number and [`ErrorKind`].
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut values = HashMap::new();
    let mut section: Option<&str> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let error = |kind| ParseError {
            line: index + 1,
            kind,
        };
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let name = match rest.strip_suffix(']') {
                Some(name) => name.trim(),
                None if rest.contains(']') => return Err(error(ErrorKind::InvalidLine)),
                None => return Err(error(ErrorKind::UnterminatedSection)),
            };
            if !is_valid_name(name) {
                return Err(error(ErrorKind::InvalidSectionName));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(error(ErrorKind::InvalidLine));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(error(ErrorKind::InvalidKey));
        }
        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if values.contains_key(&full_key) {
            return Err(error(ErrorKind::DuplicateKey));
        }
        values.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { values })
}

/// Returns `true` if `name` is a non-empty key or section name made of ASCII
/// letters, digits, `_` and `-`.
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
    fn parses_example() {
        let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
        let config = parse_config(text).unwrap();
        assert_eq!(config.len(), 3);
        assert_eq!(config.get("name"), Some("demo"));
        assert_eq!(config.get("server.host"), Some("127.0.0.1"));
        assert_eq!(config.get("server.port"), Some("8080"));
        assert_eq!(config.get("port"), None);
    }

    #[test]
    fn empty_input_is_empty_config() {
        let config = parse_config("").unwrap();
        assert_eq!(config.len(), 0);
        assert!(config.is_empty());
    }

    #[test]
    fn ignores_blank_and_indented_comment_lines() {
        let config = parse_config("   \n\t\n   # indented comment\na = 1").unwrap();
        assert_eq!(config.len(), 1);
        assert_eq!(config.get("a"), Some("1"));
    }

    #[test]
    fn trims_key_and_value() {
        let config = parse_config("  key   =   some value  \n").unwrap();
        assert_eq!(config.get("key"), Some("some value"));
    }

    #[test]
    fn value_may_be_empty() {
        let config = parse_config("key =\nother =   \n").unwrap();
        assert_eq!(config.get("key"), Some(""));
        assert_eq!(config.get("other"), Some(""));
    }

    #[test]
    fn value_is_rest_of_line() {
        let config = parse_config("url = a=b # not a comment\n").unwrap();
        assert_eq!(config.get("url"), Some("a=b # not a comment"));
    }

    #[test]
    fn accepts_crlf_line_endings() {
        let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(config.get("a"), Some("1"));
        assert_eq!(config.get("s.b"), Some("2"));
    }

    #[test]
    fn key_allows_letters_digits_underscore_and_dash() {
        let config = parse_config("Key_1-x = v\n").unwrap();
        assert_eq!(config.get("Key_1-x"), Some("v"));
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
    fn reopening_section_adds_keys() {
        let config = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").unwrap();
        assert_eq!(config.get("a.x"), Some("1"));
        assert_eq!(config.get("a.y"), Some("2"));
    }

    #[test]
    fn duplicate_key_is_error() {
        assert_eq!(parse_err("a = 1\na = 2\n"), (2, ErrorKind::DuplicateKey));
    }

    #[test]
    fn duplicate_key_in_reopened_section_is_error() {
        assert_eq!(
            parse_err("[s]\nk = 1\n[t]\n[s]\nk = 2\n"),
            (5, ErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn line_without_equals_is_error() {
        assert_eq!(parse_err("a = 1\njust text\n"), (2, ErrorKind::InvalidLine));
    }

    #[test]
    fn empty_key_is_error() {
        assert_eq!(parse_err("# c\n = value\n"), (2, ErrorKind::InvalidKey));
    }

    #[test]
    fn invalid_key_characters_are_error() {
        assert_eq!(parse_err("a.b = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(parse_err("my key = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(parse_err("clé = 1\n"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn unterminated_section_is_error() {
        assert_eq!(
            parse_err("a = 1\n\n[server\n"),
            (3, ErrorKind::UnterminatedSection)
        );
    }

    #[test]
    fn invalid_section_name_is_error() {
        assert_eq!(parse_err("[]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(parse_err("[a.b]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(parse_err("[a b]\n"), (1, ErrorKind::InvalidSectionName));
    }

    #[test]
    fn text_after_section_header_is_error() {
        assert_eq!(parse_err("[server] extra\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn reports_first_error() {
        assert_eq!(
            parse_err("ok = 1\nbad\n[open\n"),
            (2, ErrorKind::InvalidLine)
        );
    }

    #[test]
    fn error_display_includes_line_and_kind() {
        let err = parse_config("a = 1\n[s\n").unwrap_err();
        assert_eq!(err.to_string(), "line 2: unterminated section header");
    }

    #[test]
    fn error_implements_std_error() {
        fn assert_error<E: Error + Send + Sync + 'static>() {}
        assert_error::<ParseError>();
    }
}
