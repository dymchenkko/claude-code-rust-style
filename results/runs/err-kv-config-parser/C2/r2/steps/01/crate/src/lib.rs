//! Parse a small INI-like configuration format.
//!
//! The format consists of comments, `[section]` headers and `key = value` pairs:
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
//! - `key = value` sets a value. Whitespace around the key and the value is trimmed;
//!   the value is the rest of the line and may be empty.
//! - Keys consist only of ASCII letters, digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`.
//!
//! Use [`parse_config`] to obtain a [`Config`], then look values up with [`Config::get`].
//! Invalid input yields a [`ParseError`] that reports the 1-based line number and the
//! kind of problem.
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

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
///
/// Keys defined inside a section are stored as `section.key`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: BTreeMap<String, String>,
}

impl Config {
    /// Returns the value stored under the full `key`, if any.
    ///
    /// For keys defined inside a section, pass `section.key`.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("[server]\nhost = localhost\n")?;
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

/// Parses configuration `text` into a [`Config`].
///
/// Both `\n` and `\r\n` line endings are accepted.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first invalid line, if any. The error reports
/// the 1-based line number via [`ParseError::line`] and the kind of problem via its
/// `is_*` methods:
///
/// - [`ParseError::is_duplicate_key`]: the same full key is set twice.
/// - [`ParseError::is_invalid_key`]: a key or section name is empty or contains
///   characters other than ASCII letters, digits, `_` and `-`.
/// - [`ParseError::is_unterminated_section`]: a section header lacks its closing `]`.
/// - [`ParseError::is_malformed_line`]: the line is neither a comment, a section header
///   nor a `key = value` pair.
///
/// # Examples
///
/// ```
/// let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
/// assert_eq!(err.line(), 2);
/// assert!(err.is_duplicate_key());
/// ```
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut entries = BTreeMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some(close) = rest.find(']') else {
                return Err(ParseError::new(line_no, ErrorKind::UnterminatedSection));
            };
            if !rest[close + 1..].trim().is_empty() {
                return Err(ParseError::new(line_no, ErrorKind::MalformedLine));
            }
            let name = rest[..close].trim();
            if !is_valid_key(name) {
                return Err(ParseError::new(line_no, ErrorKind::InvalidKey));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::new(line_no, ErrorKind::MalformedLine));
        };
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(ParseError::new(line_no, ErrorKind::InvalidKey));
        }

        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        match entries.entry(full_key) {
            Entry::Occupied(_) => {
                return Err(ParseError::new(line_no, ErrorKind::DuplicateKey));
            }
            Entry::Vacant(slot) => {
                slot.insert(value.trim().to_owned());
            }
        }
    }

    Ok(Config { entries })
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An error returned by [`parse_config`] when the input is invalid.
///
/// Use [`line`](Self::line) to get the 1-based line number of the offending line and the
/// `is_*` methods to find out what kind of problem it was.
pub struct ParseError {
    line: usize,
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateKey,
    InvalidKey,
    UnterminatedSection,
    MalformedLine,
}

impl ParseError {
    fn new(line: usize, kind: ErrorKind) -> Self {
        Self {
            line,
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the 1-based number of the line where the problem was found.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns `true` if the same full key was set more than once.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns `true` if a key or section name was empty or contained invalid characters.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section header was missing its closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if a line was neither a comment, a section header nor a
    /// `key = value` pair.
    #[must_use]
    pub fn is_malformed_line(&self) -> bool {
        self.kind == ErrorKind::MalformedLine
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseError")
            .field("line", &self.line)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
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
        write!(f, "line {}: {what}", self.line)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(text: &str) -> ParseError {
        parse_config(text).expect_err("input should be rejected")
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
    fn empty_input() {
        let config = parse_config("").unwrap();
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
        assert!(
            parse_config("\n   \n  # only comments\n")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn trims_and_keeps_rest_of_line() {
        let config = parse_config("  key-1_A   =   a = b # not a comment  \nempty =\n").unwrap();
        assert_eq!(config.get("key-1_A"), Some("a = b # not a comment"));
        assert_eq!(config.get("empty"), Some(""));
    }

    #[test]
    fn crlf_line_endings() {
        let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(config.get("a"), Some("1"));
        assert_eq!(config.get("s.b"), Some("2"));
    }

    #[test]
    fn indented_comment_and_section() {
        let config = parse_config("   # c\n  [ s ]  \nk=v").unwrap();
        assert_eq!(config.get("s.k"), Some("v"));
    }

    #[test]
    fn same_key_in_different_sections_is_allowed() {
        let config = parse_config("k = 0\n[a]\nk = 1\n[b]\nk = 2\n[a]\nother = 3\n").unwrap();
        assert_eq!(config.len(), 4);
        assert_eq!(config.get("k"), Some("0"));
        assert_eq!(config.get("a.k"), Some("1"));
        assert_eq!(config.get("b.k"), Some("2"));
        assert_eq!(config.get("a.other"), Some("3"));
    }

    #[test]
    fn duplicate_key() {
        let e = err("a = 1\n\na = 2\n");
        assert_eq!(e.line(), 3);
        assert!(e.is_duplicate_key());

        let e = err("[s]\nk = 1\n[t]\n[s]\nk = 2\n");
        assert_eq!(e.line(), 5);
        assert!(e.is_duplicate_key());
    }

    #[test]
    fn malformed_line() {
        let e = err("a = 1\njust some text\n");
        assert_eq!(e.line(), 2);
        assert!(e.is_malformed_line());

        let e = err("[s] trailing\n");
        assert_eq!(e.line(), 1);
        assert!(e.is_malformed_line());
    }

    #[test]
    fn invalid_key() {
        for text in [
            "= value",
            "  = value",
            "a b = c",
            "a.b = c",
            "ключ = v",
            "[]",
            "[a b]",
            "[a.b]",
        ] {
            let e = err(&format!("# header\n{text}\n"));
            assert_eq!(e.line(), 2, "{text:?}");
            assert!(e.is_invalid_key(), "{text:?}");
        }
    }

    #[test]
    fn unterminated_section() {
        let e = err("a = 1\n[server\nport = 1\n");
        assert_eq!(e.line(), 2);
        assert!(e.is_unterminated_section());
        assert!(!e.is_malformed_line());
    }

    #[test]
    fn kinds_are_exclusive() {
        let e = err("a = 1\na = 1\n");
        assert!(e.is_duplicate_key());
        assert!(!e.is_invalid_key());
        assert!(!e.is_unterminated_section());
        assert!(!e.is_malformed_line());
    }

    #[test]
    fn display_mentions_line() {
        assert_eq!(
            err("x\n").to_string(),
            "line 1: expected a comment, `[section]` or `key = value`"
        );
        assert_eq!(err("a=1\na=2").to_string(), "line 2: duplicate key");
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_bounds<T: std::error::Error + Send + Sync + 'static>() {}
        assert_bounds::<ParseError>();
    }
}
