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
//! * Blank lines and lines whose first non-whitespace character is `#` are ignored.
//! * `[section]` starts a section. Whitespace inside the brackets is trimmed.
//! * `key = value` sets a value. Whitespace around the key and value is trimmed; the value is
//!   the rest of the line (it may contain `=` and may be empty).
//! * Keys and section names contain only ASCII letters, digits, `_` and `-`.
//! * Inside a section, a key is stored as `section.key`.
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
    values: HashMap<String, String>,
}

impl Config {
    /// Returns the value for a full key (e.g. `"name"` or `"server.port"`).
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
}

/// The kind of problem found while parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key (including its section) was set more than once.
    DuplicateKey,
    /// The line is not a comment, a section header, or a `key = value` pair.
    InvalidLine,
    /// The key of a `key = value` pair is empty or contains disallowed characters.
    InvalidKey,
    /// The name in a `[section]` header is empty or contains disallowed characters.
    InvalidSectionName,
    /// A section header starts with `[` but has no closing `]`.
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

/// An error returned by [`parse_config`], identifying the offending line and the problem.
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

fn is_valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Parses configuration text.
///
/// Returns the first problem found as a [`ParseError`] carrying the 1-based line number and
/// the [`ErrorKind`].
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut values = HashMap::new();
    let mut section: Option<String> = None;

    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let err = |kind| ParseError {
            line: line_no,
            kind,
        };
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else {
                return Err(err(ErrorKind::UnterminatedSection));
            };
            if !rest[end + 1..].trim().is_empty() {
                return Err(err(ErrorKind::InvalidLine));
            }
            let name = rest[..end].trim();
            if !is_valid_name(name) {
                return Err(err(ErrorKind::InvalidSectionName));
            }
            section = Some(name.to_owned());
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(err(ErrorKind::InvalidLine));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(err(ErrorKind::InvalidKey));
        }
        let full_key = match &section {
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
        assert!(
            parse_config("\n  \n# only comments\n   # indented\n")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn trims_and_keeps_rest_of_line() {
        let c =
            parse_config("  key-1_A   =   a = b # not a comment  \nempty =\nalso=   \n").unwrap();
        assert_eq!(c.get("key-1_A"), Some("a = b # not a comment"));
        assert_eq!(c.get("empty"), Some(""));
        assert_eq!(c.get("also"), Some(""));
    }

    #[test]
    fn crlf_line_endings() {
        let c = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(c.get("a"), Some("1"));
        assert_eq!(c.get("s.b"), Some("2"));
    }

    #[test]
    fn section_switching_and_reopening() {
        let c = parse_config("[a]\nx = 1\n[b]\nx = 2\n[a]\ny = 3\n[ c ]\nz = 4\n").unwrap();
        assert_eq!(c.get("a.x"), Some("1"));
        assert_eq!(c.get("b.x"), Some("2"));
        assert_eq!(c.get("a.y"), Some("3"));
        assert_eq!(c.get("c.z"), Some("4"));
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn same_key_in_different_sections_is_fine() {
        let c = parse_config("x = 0\n[a]\nx = 1\n").unwrap();
        assert_eq!(c.get("x"), Some("0"));
        assert_eq!(c.get("a.x"), Some("1"));
    }

    #[test]
    fn duplicate_key() {
        assert_eq!(
            err_of("a = 1\nb = 2\na = 3\n"),
            (3, ErrorKind::DuplicateKey)
        );
        assert_eq!(
            err_of("[s]\nk = 1\n[t]\n[s]\nk = 2\n"),
            (5, ErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn invalid_line() {
        assert_eq!(err_of("a = 1\njust text\n"), (2, ErrorKind::InvalidLine));
        assert_eq!(err_of("[s] trailing\n"), (1, ErrorKind::InvalidLine));
    }

    #[test]
    fn invalid_key() {
        assert_eq!(err_of("= value\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("\n  =\n"), (2, ErrorKind::InvalidKey));
        assert_eq!(err_of("a b = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("a.b = 1\n"), (1, ErrorKind::InvalidKey));
        assert_eq!(err_of("ключ = 1\n"), (1, ErrorKind::InvalidKey));
    }

    #[test]
    fn invalid_section_name() {
        assert_eq!(err_of("[]\n"), (1, ErrorKind::InvalidSectionName));
        assert_eq!(err_of("x = 1\n[a.b]\n"), (2, ErrorKind::InvalidSectionName));
        assert_eq!(err_of("[a b]\n"), (1, ErrorKind::InvalidSectionName));
    }

    #[test]
    fn unterminated_section() {
        assert_eq!(
            err_of("a = 1\n\n[server\n"),
            (3, ErrorKind::UnterminatedSection)
        );
    }

    #[test]
    fn reports_first_error() {
        assert_eq!(err_of("ok = 1\nbad\n[nope\n"), (2, ErrorKind::InvalidLine));
    }

    #[test]
    fn error_display_and_trait() {
        let e = parse_config("a = 1\n[x\n").unwrap_err();
        assert_eq!(e.to_string(), "line 2: unterminated section header");
        let boxed: Box<dyn Error> = Box::new(e);
        assert!(boxed.source().is_none());
    }
}
