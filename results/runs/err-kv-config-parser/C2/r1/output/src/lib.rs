//! Parse a small INI-like configuration format.
//!
//! The format consists of comments, section headers and `key = value` pairs:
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
//! # Rules
//!
//! - Blank lines and lines whose first non-whitespace character is `#` are ignored.
//! - `[section]` starts a section. Whitespace just inside the brackets is trimmed.
//! - `key = value` sets a value. Whitespace around the key and the value is trimmed.
//!   The value is the rest of the line after the first `=` and may be empty.
//! - Keys and section names consist only of ASCII letters, digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`.
//! - Setting the same full key twice is an error.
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

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
///
/// Keys defined inside a `[section]` are stored as `section.key`.
/// Create one with [`parse_config`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: BTreeMap<String, String>,
}

impl Config {
    /// Returns the value stored under `key`, or `None` if the key is not present.
    ///
    /// Keys inside a section are looked up by their full name, e.g. `"server.port"`.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("[server]\nport = 8080\n")?;
    ///
    /// assert_eq!(config.get("server.port"), Some("8080"));
    /// assert_eq!(config.get("port"), None);
    /// # Ok::<(), kvconf::ParseError>(())
    /// ```
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Returns the number of keys in the configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("a = 1\nb = 2\n")?;
    ///
    /// assert_eq!(config.len(), 2);
    /// # Ok::<(), kvconf::ParseError>(())
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the configuration contains no keys.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("# only a comment\n")?;
    ///
    /// assert!(config.is_empty());
    /// # Ok::<(), kvconf::ParseError>(())
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Parses configuration text into a [`Config`].
///
/// See the [crate-level documentation](crate) for the format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found, including its 1-based
/// line number, if the text:
///
/// - contains a line that is not blank, a comment, a section header or a `key = value` pair
///   ([`ParseError::is_malformed_line`]),
/// - contains an empty key or a key with characters other than ASCII letters, digits,
///   `_` and `-` ([`ParseError::is_invalid_key`]),
/// - contains an empty or invalid section name ([`ParseError::is_invalid_section_name`]),
/// - contains a section header missing its closing `]`
///   ([`ParseError::is_unterminated_section`]),
/// - sets the same full key more than once ([`ParseError::is_duplicate_key`]).
///
/// # Examples
///
/// ```
/// let config = kvconf::parse_config("[server]\nhost = 127.0.0.1\n")?;
///
/// assert_eq!(config.get("server.host"), Some("127.0.0.1"));
/// # Ok::<(), kvconf::ParseError>(())
/// ```
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut entries = BTreeMap::new();
    let mut section: Option<&str> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                let kind = if rest.contains(']') {
                    // Something follows the closing bracket, e.g. `[a] b`.
                    ErrorKind::MalformedLine
                } else {
                    ErrorKind::UnterminatedSection
                };
                return Err(ParseError::new(kind, line_number));
            };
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

/// Returns `true` if `name` is a non-empty string of ASCII letters, digits, `_` and `-`.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An error produced when configuration text is invalid.
///
/// Use [`line`](Self::line) to find where the problem is and the `is_*` methods to find
/// out what kind of problem it is. Exactly one `is_*` method returns `true` for any given
/// error. New kinds of problems may be added in future versions.
///
/// # Examples
///
/// ```
/// let err = kvconf::parse_config("ok = 1\n[server\n").unwrap_err();
///
/// assert_eq!(err.line(), 2);
/// assert!(err.is_unterminated_section());
/// println!("{err}"); // "line 2: unterminated section header (missing `]`)"
/// ```
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    line: usize,
    backtrace: Backtrace,
}

/// The kind of problem behind a [`ParseError`]; kept private so kinds can evolve.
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

    /// Returns `true` if a line is neither blank, a comment, a section header nor a
    /// `key = value` pair (for example, it has no `=`, or text follows a section's `]`).
    #[must_use]
    pub fn is_malformed_line(&self) -> bool {
        self.kind == ErrorKind::MalformedLine
    }

    /// Returns `true` if a key is empty or contains characters other than ASCII letters,
    /// digits, `_` and `-`.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section name is empty or contains characters other than ASCII
    /// letters, digits, `_` and `-`.
    #[must_use]
    pub fn is_invalid_section_name(&self) -> bool {
        self.kind == ErrorKind::InvalidSectionName
    }

    /// Returns `true` if a section header starts with `[` but has no closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if the same full key (including its section) is set more than once.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled through `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.kind {
            ErrorKind::MalformedLine => {
                "expected a comment, a `[section]` header or a `key = value` pair"
            }
            ErrorKind::InvalidKey => {
                "invalid key (must be non-empty ASCII letters, digits, `_` or `-`)"
            }
            ErrorKind::InvalidSectionName => {
                "invalid section name (must be non-empty ASCII letters, digits, `_` or `-`)"
            }
            ErrorKind::UnterminatedSection => "unterminated section header (missing `]`)",
            ErrorKind::DuplicateKey => "duplicate key",
        };
        write!(f, "line {}: {message}", self.line)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(text: &str) -> ParseError {
        match parse_config(text) {
            Ok(config) => unreachable!("expected an error, got {config:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn parses_example() {
        let text = "# comment\nname = demo\n\n[server]\nhost = 127.0.0.1\nport = 8080\n";
        let config = parse_config(text).expect("valid config");
        assert_eq!(config.len(), 3);
        assert_eq!(config.get("name"), Some("demo"));
        assert_eq!(config.get("server.host"), Some("127.0.0.1"));
        assert_eq!(config.get("server.port"), Some("8080"));
        assert_eq!(config.get("port"), None);
        assert_eq!(config.get("server"), None);
    }

    #[test]
    fn empty_input_is_empty_config() {
        let config = parse_config("").expect("valid config");
        assert!(config.is_empty());
        assert_eq!(config.len(), 0);
        assert_eq!(config, Config::default());
    }

    #[test]
    fn ignores_blank_and_comment_lines() {
        let config = parse_config("\n   \n\t\n# a\n   # indented = comment\n").expect("valid");
        assert!(config.is_empty());
    }

    #[test]
    fn trims_key_and_value() {
        let config = parse_config("   key   =   some value  \n").expect("valid");
        assert_eq!(config.get("key"), Some("some value"));
    }

    #[test]
    fn value_may_be_empty() {
        let config = parse_config("a =\nb =   \n").expect("valid");
        assert_eq!(config.get("a"), Some(""));
        assert_eq!(config.get("b"), Some(""));
    }

    #[test]
    fn value_is_rest_of_line() {
        let config = parse_config("url = a=b # not a comment\n").expect("valid");
        assert_eq!(config.get("url"), Some("a=b # not a comment"));
    }

    #[test]
    fn key_without_spaces_around_equals() {
        let config = parse_config("a=1\n").expect("valid");
        assert_eq!(config.get("a"), Some("1"));
    }

    #[test]
    fn allows_all_key_characters() {
        let config = parse_config("aZ09_-x = 1\n[s_1-B]\nk = 2\n").expect("valid");
        assert_eq!(config.get("aZ09_-x"), Some("1"));
        assert_eq!(config.get("s_1-B.k"), Some("2"));
    }

    #[test]
    fn handles_crlf_line_endings() {
        let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").expect("valid");
        assert_eq!(config.get("a"), Some("1"));
        assert_eq!(config.get("s.b"), Some("2"));
    }

    #[test]
    fn trims_section_name() {
        let config = parse_config("[ server ]\nport = 1\n").expect("valid");
        assert_eq!(config.get("server.port"), Some("1"));
    }

    #[test]
    fn same_key_in_different_sections_is_fine() {
        let config = parse_config("port = 1\n[a]\nport = 2\n[b]\nport = 3\n").expect("valid");
        assert_eq!(config.len(), 3);
        assert_eq!(config.get("port"), Some("1"));
        assert_eq!(config.get("a.port"), Some("2"));
        assert_eq!(config.get("b.port"), Some("3"));
    }

    #[test]
    fn reopening_a_section_is_fine_without_duplicates() {
        let config = parse_config("[a]\nx = 1\n[b]\n[a]\ny = 2\n").expect("valid");
        assert_eq!(config.get("a.x"), Some("1"));
        assert_eq!(config.get("a.y"), Some("2"));
    }

    #[test]
    fn duplicate_key() {
        let e = err("a = 1\n\na = 2\n");
        assert!(e.is_duplicate_key());
        assert_eq!(e.line(), 3);
    }

    #[test]
    fn duplicate_key_in_reopened_section() {
        let e = err("[s]\nk = 1\n[t]\n[s]\nk = 2\n");
        assert!(e.is_duplicate_key());
        assert_eq!(e.line(), 5);
    }

    #[test]
    fn malformed_line() {
        let e = err("a = 1\njust some text\n");
        assert!(e.is_malformed_line());
        assert_eq!(e.line(), 2);
    }

    #[test]
    fn text_after_section_header_is_malformed() {
        let e = err("[a] b\n");
        assert!(e.is_malformed_line());
        assert_eq!(e.line(), 1);
    }

    #[test]
    fn empty_key() {
        let e = err("x = 1\n = value\n");
        assert!(e.is_invalid_key());
        assert_eq!(e.line(), 2);
    }

    #[test]
    fn invalid_key_characters() {
        for text in ["a b = 1", "a.b = 1", "ключ = 1", "a$ = 1", "a]b = 1"] {
            let e = parse_config(text).expect_err(text);
            assert!(e.is_invalid_key(), "{text}");
            assert_eq!(e.line(), 1);
        }
    }

    #[test]
    fn invalid_section_name() {
        for text in ["[]", "[ ]", "[a b]", "[a.b]", "[a]]", "[[a]]"] {
            let e = parse_config(text).expect_err(text);
            assert!(e.is_invalid_section_name(), "{text}");
            assert_eq!(e.line(), 1);
        }
    }

    #[test]
    fn unterminated_section() {
        let e = err("# c\n\n[server\nport = 1\n");
        assert!(e.is_unterminated_section());
        assert_eq!(e.line(), 3);
    }

    #[test]
    fn reports_first_error() {
        let e = err("ok = 1\nbad line\n[unterminated\n");
        assert!(e.is_malformed_line());
        assert_eq!(e.line(), 2);
    }

    #[test]
    fn exactly_one_kind_matches() {
        for text in ["a\n", "= 1\n", "[]\n", "[a\n", "a=1\na=2\n"] {
            let e = err(text);
            let matches = [
                e.is_malformed_line(),
                e.is_invalid_key(),
                e.is_invalid_section_name(),
                e.is_unterminated_section(),
                e.is_duplicate_key(),
            ];
            assert_eq!(matches.iter().filter(|m| **m).count(), 1, "{text}");
        }
    }

    #[test]
    fn display_includes_line_number() {
        assert_eq!(err("a\n").to_string().split(':').next(), Some("line 1"));
        assert_eq!(err("a=1\na=2").to_string(), "line 2: duplicate key");
    }

    #[test]
    fn error_is_send_sync_and_std_error() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<ParseError>();
    }

    #[test]
    fn config_is_send_sync() {
        fn assert_traits<T: Send + Sync + 'static>() {}
        assert_traits::<Config>();
    }
}
