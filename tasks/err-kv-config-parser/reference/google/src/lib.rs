//! Parse a small INI-like configuration format.
//!
//! Reference solution following the Google Rust style guide.

use std::collections::HashMap;
use std::fmt;

/// A parsed configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    values: HashMap<String, String>,
}

impl Config {
    /// Returns the value for a full key such as `server.port`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Number of keys.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// True if there are no keys.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// The kind of problem found on a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The same full key was set twice.
    DuplicateKey,
    /// The line is not a comment, section header or key/value pair.
    MalformedLine,
    /// A key or section name is empty or contains invalid characters.
    InvalidName,
    /// A section header is missing its closing bracket.
    UnterminatedSection,
}

/// Error returned by [`parse_config`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use]
pub struct ParseConfigError {
    line: usize,
    kind: ErrorKind,
}

impl ParseConfigError {
    /// 1-based line number of the problem.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::DuplicateKey => "duplicate key",
            ErrorKind::MalformedLine => "malformed line",
            ErrorKind::InvalidName => "invalid name",
            ErrorKind::UnterminatedSection => "unterminated section header",
        };
        write!(f, "{what} on line {}", self.line)
    }
}

impl std::error::Error for ParseConfigError {}

/// Parses configuration text.
///
/// # Errors
///
/// Returns [`ParseConfigError`] for the first invalid line.
pub fn parse_config(text: &str) -> Result<Config, ParseConfigError> {
    parse_lines(text).map_err(|(line, kind)| ParseConfigError { line, kind })
}

fn is_valid_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse_lines(text: &str) -> Result<Config, (usize, ErrorKind)> {
    let mut values = HashMap::new();
    let mut section: Option<String> = None;
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err((line_no, ErrorKind::UnterminatedSection));
            };
            let name = name.trim();
            if !is_valid_name(name) {
                return Err((line_no, ErrorKind::InvalidName));
            }
            section = Some(name.to_string());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err((line_no, ErrorKind::MalformedLine));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err((line_no, ErrorKind::InvalidName));
        }
        let full_key = match &section {
            Some(s) => format!("{s}.{key}"),
            None => key.to_string(),
        };
        if values.insert(full_key, value.trim().to_string()).is_some() {
            return Err((line_no, ErrorKind::DuplicateKey));
        }
    }
    Ok(Config { values })
}
