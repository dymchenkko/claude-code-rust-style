//! Parsing of individual log lines.
//!
//! A log line has the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! where the timestamp and target contain no spaces, fields are separated by
//! exactly one space, and the message is the rest of the line (possibly empty).

use std::fmt;
use std::str::FromStr;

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

    /// Parses a level name ignoring ASCII case (`warn`, `Warn`, `WARN`).
    /// Use [`str::parse`] for the strict, uppercase-only form used in logs.
    pub fn from_name_ignore_case(s: &str) -> Result<Level, ParseLevelError> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError(s.to_owned()))
    }

    /// The level as it appears in a log line (uppercase).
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

/// Error returned when a string is not one of the uppercase level names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError(String);

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level {:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.0
        )
    }
}

impl std::error::Error for ParseLevelError {}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses an uppercase level name. Matching is case-sensitive.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError(s.to_owned()))
    }
}

/// A successfully parsed log line. Fields borrow from the input line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogRecord<'a> {
    pub timestamp: &'a str,
    pub level: Level,
    /// The target, without the trailing `:`.
    pub target: &'a str,
    /// The rest of the line after `<target>: `; may be empty.
    pub message: &'a str,
}

/// Why a line is malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp (or it is followed by more than one space).
    MissingLevel,
    /// The level field is not one of the uppercase level names.
    InvalidLevel(ParseLevelError),
    /// Nothing follows the level (or it is followed by more than one space).
    MissingTarget,
    /// The target field does not end with `:`.
    TargetMissingColon(String),
    /// The target field is just `:`.
    EmptyTarget,
    /// The `<target>:` field is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("empty line"),
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::InvalidLevel(e) => e.fmt(f),
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::TargetMissingColon(t) => {
                write!(f, "target {t:?} is not followed by ':'")
            }
            ParseError::EmptyTarget => f.write_str("empty target before ':'"),
            ParseError::MissingMessageSeparator => {
                f.write_str("missing space between target and message")
            }
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ParseError::InvalidLevel(e) => Some(e),
            _ => None,
        }
    }
}

/// Splits `s` at the first space, returning `(s, None)` if there is none.
fn split_field(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((field, rest)) => (field, Some(rest)),
        None => (s, None),
    }
}

/// Parses a single log line.
///
/// A trailing `\n` or `\r\n` is ignored, so lines can be passed with or
/// without their terminator.
///
/// The target may itself contain `:` (e.g. `my_crate::server:`); only the
/// final `:` of the target field is treated as the separator.
pub fn parse_line(line: &str) -> Result<LogRecord<'_>, ParseError> {
    let line = line
        .strip_suffix('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .unwrap_or(line);

    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let (timestamp, rest) = split_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }
    let rest = rest.ok_or(ParseError::MissingLevel)?;

    let (level, rest) = split_field(rest);
    if level.is_empty() {
        return Err(ParseError::MissingLevel);
    }
    let level: Level = level.parse().map_err(ParseError::InvalidLevel)?;
    let rest = rest.ok_or(ParseError::MissingTarget)?;

    let (target_field, message) = split_field(rest);
    if target_field.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target_field
        .strip_suffix(':')
        .ok_or_else(|| ParseError::TargetMissingColon(target_field.to_owned()))?;
    if target.is_empty() {
        return Err(ParseError::EmptyTarget);
    }
    let message = message.ok_or(ParseError::MissingMessageSeparator)?;

    Ok(LogRecord {
        timestamp,
        level,
        target,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_level(s: &str) -> ParseError {
        ParseError::InvalidLevel(ParseLevelError(s.to_owned()))
    }

    #[test]
    fn parses_example_line() {
        let record =
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
        assert_eq!(
            record,
            LogRecord {
                timestamp: "2026-11-21T10:00:00Z",
                level: Level::Info,
                target: "http.server",
                message: "request served in 12ms",
            }
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("ts {level} t: m");
            assert_eq!(parse_line(&line).unwrap().level, level);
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
    fn level_from_name_ignore_case() {
        assert_eq!(Level::from_name_ignore_case("warn"), Ok(Level::Warn));
        assert_eq!(Level::from_name_ignore_case("Error"), Ok(Level::Error));
        assert_eq!(Level::from_name_ignore_case("TRACE"), Ok(Level::Trace));
        assert!(Level::from_name_ignore_case("warning").is_err());
        assert!(Level::from_name_ignore_case("").is_err());
    }

    #[test]
    fn empty_message_is_allowed() {
        let record = parse_line("ts WARN app: ").unwrap();
        assert_eq!(record.target, "app");
        assert_eq!(record.message, "");
    }

    #[test]
    fn message_keeps_spaces_and_colons_verbatim() {
        let record = parse_line("ts ERROR db: failed:  retrying  ").unwrap();
        assert_eq!(record.message, "failed:  retrying  ");
    }

    #[test]
    fn target_may_contain_colons() {
        let record = parse_line("ts DEBUG my_crate::server: hi").unwrap();
        assert_eq!(record.target, "my_crate::server");
        assert_eq!(record.message, "hi");
    }

    #[test]
    fn timestamp_is_any_token_without_spaces() {
        let record = parse_line("12345 INFO a: b").unwrap();
        assert_eq!(record.timestamp, "12345");
    }

    #[test]
    fn strips_line_terminator() {
        assert_eq!(parse_line("ts INFO a: b\n").unwrap().message, "b");
        assert_eq!(parse_line("ts INFO a: b\r\n").unwrap().message, "b");
        assert_eq!(parse_line("ts INFO a: \n").unwrap().message, "");
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(parse_line(""), Err(ParseError::Empty));
        assert_eq!(parse_line("\n"), Err(ParseError::Empty));
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(parse_line(" INFO a: b"), Err(ParseError::MissingTimestamp));
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(parse_line("ts"), Err(ParseError::MissingLevel));
        assert_eq!(parse_line("ts "), Err(ParseError::MissingLevel));
        assert_eq!(parse_line("ts  INFO a: b"), Err(ParseError::MissingLevel));
    }

    #[test]
    fn rejects_unknown_or_lowercase_level() {
        assert_eq!(parse_line("ts info a: b"), Err(invalid_level("info")));
        assert_eq!(parse_line("ts WARNING a: b"), Err(invalid_level("WARNING")));
        assert_eq!(parse_line("ts FATAL a: b"), Err(invalid_level("FATAL")));
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(parse_line("ts INFO"), Err(ParseError::MissingTarget));
        assert_eq!(parse_line("ts INFO "), Err(ParseError::MissingTarget));
        assert_eq!(parse_line("ts INFO  a: b"), Err(ParseError::MissingTarget));
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            parse_line("ts INFO app message"),
            Err(ParseError::TargetMissingColon("app".into()))
        );
        assert_eq!(
            parse_line("ts INFO app : message"),
            Err(ParseError::TargetMissingColon("app".into()))
        );
        assert_eq!(
            parse_line("ts INFO app"),
            Err(ParseError::TargetMissingColon("app".into()))
        );
    }

    #[test]
    fn rejects_empty_target() {
        assert_eq!(parse_line("ts INFO : msg"), Err(ParseError::EmptyTarget));
    }

    #[test]
    fn rejects_missing_space_after_target() {
        assert_eq!(
            parse_line("ts INFO app:"),
            Err(ParseError::MissingMessageSeparator)
        );
        assert_eq!(
            parse_line("ts INFO app:msg"),
            Err(ParseError::TargetMissingColon("app:msg".into()))
        );
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            parse_line("ts info a: b").unwrap_err().to_string(),
            "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            parse_line("ts INFO app msg").unwrap_err().to_string(),
            "target \"app\" is not followed by ':'"
        );
    }
}
