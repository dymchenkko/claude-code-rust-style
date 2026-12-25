//! Parsing of individual log lines.
//!
//! A well-formed line looks like this:
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! That is: a timestamp (a non-empty token with no spaces), one space, a
//! level, one space, a target (a non-empty token with no spaces) followed
//! directly by `:`, one space, and the message (the rest of the line, possibly
//! empty).

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record, ordered from least to most severe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

    /// Returns the level as it appears in a log line, e.g. `"WARN"`.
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

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses a level name. Only the exact uppercase spellings used in log
    /// lines (`TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`) are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or(ParseLevelError)
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseLevelError;

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected one of TRACE, DEBUG, INFO, WARN or ERROR")
    }
}

impl Error for ParseLevelError {}

/// A single parsed log line.
///
/// The fields borrow from the line that was parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// The timestamp, exactly as written. It is not validated or interpreted.
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target, without the trailing `:`.
    pub target: &'a str,
    /// The message; may be empty.
    pub message: &'a str,
}

/// The reason a line could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line does not start with a timestamp (e.g. it starts with a
    /// space).
    MissingTimestamp,
    /// Nothing follows the timestamp where the level should be.
    MissingLevel,
    /// The level field is not one of the recognized level names. Holds the
    /// text that was found.
    UnknownLevel(String),
    /// Nothing follows the level where the target should be.
    MissingTarget,
    /// The target is not followed directly by `:`.
    MissingColon,
    /// The `:` after the target is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("line is empty"),
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::UnknownLevel(found) => {
                write!(f, "unknown level {found:?}, {}", ParseLevelError)
            }
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::MissingColon => f.write_str("target is not followed by ':'"),
            ParseError::MissingMessageSeparator => f.write_str("expected a space after 'target:'"),
        }
    }
}

impl Error for ParseError {}

/// Parses a single log line into a [`Record`].
///
/// A trailing line terminator (`\n` or `\r\n`) is ignored, so lines read
/// with or without their terminator parse the same way. Fields are separated
/// by exactly one space; any extra spaces make the line malformed, except
/// within the message, which is kept verbatim.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found if the line
/// does not match the expected format.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
/// assert_eq!(record.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(record.level, Level::Info);
/// assert_eq!(record.target, "http.server");
/// assert_eq!(record.message, "request served in 12ms");
/// # Ok::<(), logsum::ParseError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let (timestamp, rest) = split_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }

    let (level, rest) = split_field(rest.ok_or(ParseError::MissingLevel)?);
    if level.is_empty() {
        return Err(ParseError::MissingLevel);
    }
    let level = level
        .parse()
        .map_err(|_| ParseError::UnknownLevel(level.to_owned()))?;

    let (target, message) = split_field(rest.ok_or(ParseError::MissingTarget)?);
    if target.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target.strip_suffix(':').ok_or(ParseError::MissingColon)?;
    if target.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let message = message.ok_or(ParseError::MissingMessageSeparator)?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

/// Removes one trailing `\n` or `\r\n`, if present.
fn strip_line_terminator(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

/// Splits `s` at the first space into the field before it and the remainder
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

    const TS: &str = "2026-11-21T10:00:00Z";

    fn record<'a>(level: Level, target: &'a str, message: &'a str) -> Record<'a> {
        Record {
            timestamp: TS,
            level,
            target,
            message,
        }
    }

    #[test]
    fn parses_example_line() {
        assert_eq!(
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms"),
            Ok(record(Level::Info, "http.server", "request served in 12ms")),
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("{TS} {level} app: hello");
            assert_eq!(parse_line(&line), Ok(record(level, "app", "hello")));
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
    fn level_round_trips_through_display_and_from_str() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn level_from_str_rejects_other_spellings() {
        for s in ["info", "Info", "WARNING", "ERR", "", " INFO"] {
            assert_eq!(s.parse::<Level>(), Err(ParseLevelError), "{s:?}");
        }
    }

    #[test]
    fn empty_message_is_allowed() {
        assert_eq!(
            parse_line(&format!("{TS} WARN app: ")),
            Ok(record(Level::Warn, "app", "")),
        );
    }

    #[test]
    fn message_is_kept_verbatim() {
        assert_eq!(
            parse_line(&format!("{TS} ERROR db:  two  spaces: and colons: ")),
            Ok(record(Level::Error, "db", " two  spaces: and colons: ")),
        );
    }

    #[test]
    fn timestamp_is_any_token_without_spaces() {
        assert_eq!(
            parse_line("whenever INFO app: hi"),
            Ok(Record {
                timestamp: "whenever",
                level: Level::Info,
                target: "app",
                message: "hi",
            }),
        );
    }

    #[test]
    fn target_may_contain_colons() {
        assert_eq!(
            parse_line(&format!("{TS} DEBUG my_crate::module: hi")),
            Ok(record(Level::Debug, "my_crate::module", "hi")),
        );
    }

    #[test]
    fn strips_line_terminator() {
        let expected = Ok(record(Level::Info, "app", "hi"));
        assert_eq!(parse_line(&format!("{TS} INFO app: hi\n")), expected);
        assert_eq!(parse_line(&format!("{TS} INFO app: hi\r\n")), expected);
    }

    #[test]
    fn strips_only_one_line_terminator() {
        assert_eq!(
            parse_line(&format!("{TS} INFO app: hi\n\n")),
            Ok(record(Level::Info, "app", "hi\n")),
        );
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(parse_line(""), Err(ParseError::Empty));
        assert_eq!(parse_line("\n"), Err(ParseError::Empty));
        assert_eq!(parse_line("\r\n"), Err(ParseError::Empty));
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(
            parse_line(" INFO app: hi"),
            Err(ParseError::MissingTimestamp)
        );
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(parse_line(TS), Err(ParseError::MissingLevel));
        assert_eq!(parse_line(&format!("{TS} ")), Err(ParseError::MissingLevel));
        assert_eq!(
            parse_line(&format!("{TS}  INFO app: hi")),
            Err(ParseError::MissingLevel),
        );
    }

    #[test]
    fn rejects_unknown_level() {
        assert_eq!(
            parse_line(&format!("{TS} info app: hi")),
            Err(ParseError::UnknownLevel("info".to_owned())),
        );
        assert_eq!(
            parse_line(&format!("{TS} FATAL app: hi")),
            Err(ParseError::UnknownLevel("FATAL".to_owned())),
        );
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(
            parse_line(&format!("{TS} INFO")),
            Err(ParseError::MissingTarget)
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO ")),
            Err(ParseError::MissingTarget)
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO  app: hi")),
            Err(ParseError::MissingTarget),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO : hi")),
            Err(ParseError::MissingTarget),
        );
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            parse_line(&format!("{TS} INFO app hi")),
            Err(ParseError::MissingColon),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app")),
            Err(ParseError::MissingColon),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app:hi")),
            Err(ParseError::MissingColon),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app : hi")),
            Err(ParseError::MissingColon),
        );
    }

    #[test]
    fn rejects_missing_space_after_colon() {
        assert_eq!(
            parse_line(&format!("{TS} INFO app:")),
            Err(ParseError::MissingMessageSeparator),
        );
    }

    #[test]
    fn errors_describe_the_problem() {
        assert_eq!(
            ParseError::UnknownLevel("info".to_owned()).to_string(),
            "unknown level \"info\", expected one of TRACE, DEBUG, INFO, WARN or ERROR",
        );
        assert_eq!(
            ParseError::MissingColon.to_string(),
            "target is not followed by ':'"
        );
    }
}
