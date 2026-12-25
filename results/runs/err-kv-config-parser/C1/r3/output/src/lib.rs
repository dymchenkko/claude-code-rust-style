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
//! - `[section]` starts a section. Whitespace inside the brackets is trimmed.
//!   Section names follow the same rules as keys.
//! - `key = value` sets a value. Whitespace around the key and the value is
//!   trimmed. The value is everything after the first `=` and may be empty.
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
//! Invalid input is reported with the 1-based line number and the kind of
//! problem:
//!
//! ```
//! use kvconf::ParseErrorKind;
//!
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert_eq!(err.kind(), ParseErrorKind::DuplicateKey);
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A parsed configuration: a set of unique keys mapped to string values.
///
/// Keys defined inside a `[section]` are stored as `section.key`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    entries: BTreeMap<String, String>,
}

impl Config {
    /// Returns the value for the full `key` (e.g. `"server.port"`), or `None`
    /// if the key is not set.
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
}

/// The kind of problem found while parsing.
///
/// New variants may be added in future releases, so matches on this type must
/// include a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The line is not blank, a comment, a section header or a `key = value`
    /// pair.
    InvalidLine,
    /// The key of a `key = value` pair is empty or contains characters other
    /// than ASCII letters, digits, `_` and `-`.
    InvalidKey,
    /// The name in a `[section]` header is empty or contains characters other
    /// than ASCII letters, digits, `_` and `-`.
    InvalidSection,
    /// A section header starts with `[` but has no closing `]`.
    UnterminatedSection,
    /// The same full key (including its section) was set more than once.
    DuplicateKey,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidLine => "expected a comment, section header or `key = value`",
            Self::InvalidKey => "key is empty or contains invalid characters",
            Self::InvalidSection => "section name is empty or contains invalid characters",
            Self::UnterminatedSection => "section header is missing a closing `]`",
            Self::DuplicateKey => "key is already set",
        };
        f.write_str(message)
    }
}

/// An error returned when the configuration text is invalid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    line: usize,
    kind: ParseErrorKind,
}

impl ParseError {
    /// Returns the 1-based number of the line where the problem was found.
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns the kind of problem that was found.
    pub fn kind(&self) -> ParseErrorKind {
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
/// Returns a [`ParseError`] describing the first invalid line, with its
/// 1-based line number and a [`ParseErrorKind`].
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
            let name = rest
                .strip_suffix(']')
                .ok_or_else(|| {
                    if rest.contains(']') {
                        error(ParseErrorKind::InvalidLine)
                    } else {
                        error(ParseErrorKind::UnterminatedSection)
                    }
                })?
                .trim();
            if !is_valid_name(name) {
                return Err(error(ParseErrorKind::InvalidSection));
            }
            section = Some(name);
            continue;
        }

        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| error(ParseErrorKind::InvalidLine))?;
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(error(ParseErrorKind::InvalidKey));
        }
        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(error(ParseErrorKind::DuplicateKey));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

/// Returns whether `name` is a non-empty string of ASCII letters, digits, `_`
/// and `-`.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_err(text: &str) -> (usize, ParseErrorKind) {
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
        assert_eq!(config.get("host"), None);
    }

    #[test]
    fn empty_input_gives_empty_config() {
        for text in ["", "\n\n", "  # only a comment\n   \n"] {
            let config = parse_config(text).unwrap();
            assert!(config.is_empty());
            assert_eq!(config.len(), 0);
        }
    }

    #[test]
    fn trims_whitespace_around_key_and_value() {
        let config = parse_config("  key   =   some value  \n").unwrap();
        assert_eq!(config.get("key"), Some("some value"));
    }

    #[test]
    fn value_may_be_empty() {
        let config = parse_config("a =\nb=   \n").unwrap();
        assert_eq!(config.get("a"), Some(""));
        assert_eq!(config.get("b"), Some(""));
    }

    #[test]
    fn value_is_rest_of_line() {
        let config = parse_config("url = http://x/?a=b # not a comment\n").unwrap();
        assert_eq!(config.get("url"), Some("http://x/?a=b # not a comment"));
    }

    #[test]
    fn key_allows_letters_digits_underscore_and_dash() {
        let config = parse_config("Ab_9-z = 1\n").unwrap();
        assert_eq!(config.get("Ab_9-z"), Some("1"));
    }

    #[test]
    fn indented_comment_is_ignored() {
        let config = parse_config("   # a = 1\nb = 2\n").unwrap();
        assert_eq!(config.len(), 1);
        assert_eq!(config.get("b"), Some("2"));
    }

    #[test]
    fn accepts_crlf_line_endings() {
        let config = parse_config("a = 1\r\n[s]\r\nb = 2\r\n").unwrap();
        assert_eq!(config.get("a"), Some("1"));
        assert_eq!(config.get("s.b"), Some("2"));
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
        assert_eq!(config.get("a.x"), Some("1"));
        assert_eq!(config.get("a.z"), Some("3"));
    }

    #[test]
    fn whitespace_inside_section_brackets_is_trimmed() {
        let config = parse_config("[ server ]\nport = 1\n").unwrap();
        assert_eq!(config.get("server.port"), Some("1"));
    }

    #[test]
    fn duplicate_key_is_rejected() {
        assert_eq!(
            parse_err("a = 1\n\na = 2\n"),
            (3, ParseErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn duplicate_key_in_reopened_section_is_rejected() {
        assert_eq!(
            parse_err("[s]\na = 1\n[t]\n[s]\na = 2\n"),
            (5, ParseErrorKind::DuplicateKey)
        );
    }

    #[test]
    fn dotted_top_level_key_is_rejected() {
        // `.` is not a key character, so `s.a` cannot collide with a
        // sectioned key.
        assert_eq!(parse_err("s.a = 1\n"), (1, ParseErrorKind::InvalidKey));
    }

    #[test]
    fn line_without_equals_is_rejected() {
        assert_eq!(
            parse_err("a = 1\njust text\n"),
            (2, ParseErrorKind::InvalidLine)
        );
    }

    #[test]
    fn empty_key_is_rejected() {
        assert_eq!(parse_err("= value\n"), (1, ParseErrorKind::InvalidKey));
        assert_eq!(parse_err("   = value\n"), (1, ParseErrorKind::InvalidKey));
    }

    #[test]
    fn invalid_key_characters_are_rejected() {
        for text in ["my key = 1", "kéy = 1", "a.b = 1", "a$ = 1"] {
            assert_eq!(parse_err(text), (1, ParseErrorKind::InvalidKey), "{text:?}");
        }
    }

    #[test]
    fn unterminated_section_is_rejected() {
        assert_eq!(
            parse_err("a = 1\n[server\n"),
            (2, ParseErrorKind::UnterminatedSection)
        );
        assert_eq!(parse_err("["), (1, ParseErrorKind::UnterminatedSection));
    }

    #[test]
    fn text_after_section_header_is_rejected() {
        assert_eq!(
            parse_err("[server] extra\n"),
            (1, ParseErrorKind::InvalidLine)
        );
    }

    #[test]
    fn invalid_section_name_is_rejected() {
        for text in ["[]", "[  ]", "[my section]", "[a.b]", "[[a]]"] {
            assert_eq!(
                parse_err(text),
                (1, ParseErrorKind::InvalidSection),
                "{text:?}"
            );
        }
    }

    #[test]
    fn reports_first_error_only() {
        assert_eq!(
            parse_err("ok = 1\nbad\n[oops\n"),
            (2, ParseErrorKind::InvalidLine)
        );
    }

    #[test]
    fn line_numbers_count_blank_and_comment_lines() {
        assert_eq!(
            parse_err("# c\n\n   \n# c\nbad\n"),
            (5, ParseErrorKind::InvalidLine)
        );
    }

    #[test]
    fn error_display_includes_line_and_kind() {
        let err = parse_config("a = 1\na = 2\n").unwrap_err();
        assert_eq!(err.to_string(), "line 2: key is already set");
    }

    #[test]
    fn error_is_std_error() {
        fn assert_error<E: Error + Send + Sync + 'static>() {}
        assert_error::<ParseError>();
    }
}
