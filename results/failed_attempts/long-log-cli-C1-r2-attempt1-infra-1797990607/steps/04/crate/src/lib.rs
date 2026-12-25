//! Summarize application log files.
//!
//! A log line has the form:
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! Fields are separated by exactly one space. The timestamp and target are
//! tokens without spaces, the level is one of `TRACE`, `DEBUG`, `INFO`, `WARN`
//! or `ERROR`, and the message is the rest of the line (possibly empty).

pub mod cli;
pub mod files;
mod filter;
mod summary;

use std::error::Error;
use std::fmt;
use std::str::FromStr;

pub use filter::Filter;
pub use summary::Summary;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`)
/// severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    /// All levels, from least to most severe.
    pub const ALL: [Level; 5] = [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ];

    /// Returns the level as it appears in a log line, e.g. `"INFO"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "TRACE",
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a string is not a valid uppercase level name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    found: String,
}

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level {:?}, expected one of TRACE, DEBUG, INFO, WARN, ERROR",
            self.found
        )
    }
}

impl Error for ParseLevelError {}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses an uppercase level name. Matching is case-sensitive.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError {
                found: s.to_owned(),
            })
    }
}

/// A successfully parsed log line.
///
/// The fields borrow from the line that was parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogRecord<'a> {
    /// The timestamp token, verbatim. It is not validated or interpreted.
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target (e.g. module path), without the trailing `:`.
    pub target: &'a str,
    /// The rest of the line after `<target>: `, verbatim. May be empty.
    pub message: &'a str,
}

/// The reason a line could not be parsed as a log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty or starts with a space.
    MissingTimestamp,
    /// No level follows the timestamp.
    MissingLevel,
    /// The level field is not a recognized level.
    InvalidLevel(ParseLevelError),
    /// No target follows the level.
    MissingTarget,
    /// The target is not directly followed by `:`.
    MissingColon,
    /// The `:` after the target is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::InvalidLevel(err) => err.fmt(f),
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::MissingColon => f.write_str("target is not followed by ':'"),
            ParseError::MissingMessageSeparator => {
                f.write_str("missing space between target ':' and message")
            }
        }
    }
}

impl Error for ParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ParseError::InvalidLevel(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ParseLevelError> for ParseError {
    fn from(err: ParseLevelError) -> Self {
        ParseError::InvalidLevel(err)
    }
}

/// Parses a single log line.
///
/// `line` must not include its line terminator; strip `\n` (or `\r\n`)
/// first, as [`str::lines`] and [`std::io::BufRead::lines`] do. Fields must be
/// separated by exactly one space, so a line ending in `target:` with no
/// trailing space is malformed, while `target: ` yields an empty message.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found if the line
/// does not match the log line format.
///
/// # Examples
///
/// ```
/// use logsum::{parse_line, Level};
///
/// let record =
///     parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")
///         .unwrap();
/// assert_eq!(record.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(record.level, Level::Info);
/// assert_eq!(record.target, "http.server");
/// assert_eq!(record.message, "request served in 12ms");
/// ```
pub fn parse_line(line: &str) -> Result<LogRecord<'_>, ParseError> {
    let (timestamp, rest) = split_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }

    let rest = rest.ok_or(ParseError::MissingLevel)?;
    let (level, rest) = split_field(rest);
    if level.is_empty() {
        return Err(ParseError::MissingLevel);
    }
    let level: Level = level.parse()?;

    let rest = rest.ok_or(ParseError::MissingTarget)?;
    let (target, message) = split_field(rest);
    if target.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target.strip_suffix(':').ok_or(ParseError::MissingColon)?;
    if target.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let message = message.ok_or(ParseError::MissingMessageSeparator)?;

    Ok(LogRecord {
        timestamp,
        level,
        target,
        message,
    })
}

/// Splits `s` at its first space into the field before it and the remainder
/// after it. The remainder is `None` if `s` contains no space.
fn split_field(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((field, rest)) => (field, Some(rest)),
        None => (s, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record<'a>(
        timestamp: &'a str,
        level: Level,
        target: &'a str,
        message: &'a str,
    ) -> LogRecord<'a> {
        LogRecord {
            timestamp,
            level,
            target,
            message,
        }
    }

    #[test]
    fn levels_are_ordered_by_severity() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
    }

    #[test]
    fn level_round_trips_through_string() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn level_parsing_is_case_sensitive() {
        assert!("info".parse::<Level>().is_err());
        assert!("Info".parse::<Level>().is_err());
        assert!("WARNING".parse::<Level>().is_err());
        assert!("".parse::<Level>().is_err());
    }

    #[test]
    fn parses_example_line() {
        assert_eq!(
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms"),
            Ok(record(
                "2026-11-21T10:00:00Z",
                Level::Info,
                "http.server",
                "request served in 12ms"
            ))
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("t {level} x: m");
            assert_eq!(parse_line(&line), Ok(record("t", level, "x", "m")));
        }
    }

    #[test]
    fn allows_empty_message() {
        assert_eq!(
            parse_line("t WARN db: "),
            Ok(record("t", Level::Warn, "db", ""))
        );
    }

    #[test]
    fn keeps_message_verbatim() {
        assert_eq!(
            parse_line("t ERROR db:  two  spaces: and colons: "),
            Ok(record(
                "t",
                Level::Error,
                "db",
                " two  spaces: and colons: "
            ))
        );
    }

    #[test]
    fn target_may_contain_colons() {
        assert_eq!(
            parse_line("t DEBUG my_crate::db: connected"),
            Ok(record("t", Level::Debug, "my_crate::db", "connected"))
        );
    }

    #[test]
    fn timestamp_is_not_interpreted() {
        assert_eq!(
            parse_line("not-a-time TRACE x: m"),
            Ok(record("not-a-time", Level::Trace, "x", "m"))
        );
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(parse_line(""), Err(ParseError::MissingTimestamp));
        assert_eq!(parse_line(" INFO x: m"), Err(ParseError::MissingTimestamp));
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(parse_line("t"), Err(ParseError::MissingLevel));
        assert_eq!(parse_line("t "), Err(ParseError::MissingLevel));
        assert_eq!(parse_line("t  INFO x: m"), Err(ParseError::MissingLevel));
    }

    #[test]
    fn rejects_invalid_level() {
        let err = parse_line("t info x: m").unwrap_err();
        assert_eq!(
            err,
            ParseError::InvalidLevel(ParseLevelError {
                found: "info".to_owned()
            })
        );
        assert!(err.to_string().contains("\"info\""));
        assert!(err.source().is_some());
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(parse_line("t INFO"), Err(ParseError::MissingTarget));
        assert_eq!(parse_line("t INFO "), Err(ParseError::MissingTarget));
        assert_eq!(parse_line("t INFO  x: m"), Err(ParseError::MissingTarget));
        assert_eq!(parse_line("t INFO : m"), Err(ParseError::MissingTarget));
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(parse_line("t INFO x m"), Err(ParseError::MissingColon));
        assert_eq!(parse_line("t INFO x"), Err(ParseError::MissingColon));
        assert_eq!(parse_line("t INFO x :m"), Err(ParseError::MissingColon));
    }

    #[test]
    fn rejects_missing_space_after_colon() {
        assert_eq!(
            parse_line("t INFO x:"),
            Err(ParseError::MissingMessageSeparator)
        );
    }

    #[test]
    fn errors_have_reasons() {
        let errors = [
            ParseError::MissingTimestamp,
            ParseError::MissingLevel,
            ParseError::MissingTarget,
            ParseError::MissingColon,
            ParseError::MissingMessageSeparator,
        ];
        for err in errors {
            assert!(!err.to_string().is_empty());
        }
    }
}
