//! Parsing of individual log lines into records.

use std::error::Error;
use std::fmt;

use crate::level::Level;

/// A single parsed log line.
///
/// The fields borrow from the line they were parsed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    /// The timestamp token, exactly as written. It is not validated or
    /// interpreted beyond containing no spaces.
    pub timestamp: &'a str,
    /// The severity of the record.
    pub level: Level,
    /// The target (e.g. `http.server`), without the trailing `:`.
    pub target: &'a str,
    /// The rest of the line after the target separator. May be empty.
    pub message: &'a str,
}

/// The reason a line could not be parsed as a [`Record`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp, or the level is empty (e.g. because
    /// of a doubled space).
    MissingLevel,
    /// The level is not one of the known uppercase level names.
    UnknownLevel(String),
    /// Nothing follows the level, or the target is empty (e.g. because of a
    /// doubled space).
    MissingTarget,
    /// The target is not followed directly by `:`. Holds the offending
    /// token.
    UnterminatedTarget(String),
    /// The target consists only of the `:` separator.
    EmptyTarget,
    /// The `:` after the target is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("line is empty"),
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::UnterminatedTarget(token) => {
                write!(f, "target {token:?} is not followed by ':'")
            }
            ParseError::EmptyTarget => f.write_str("target is empty"),
            ParseError::MissingMessageSeparator => {
                f.write_str("expected a space after the target's ':'")
            }
        }
    }
}

impl Error for ParseError {}

/// Parses one log line of the form `<timestamp> <LEVEL> <target>: <message>`.
///
/// Fields are separated by exactly one space. The timestamp and target may
/// not contain spaces; the target may contain `:` (e.g. `app::db`), and only
/// its final `:` is treated as the separator. The message is everything after
/// the space following that `:`, and may be empty or contain any characters.
///
/// `line` should not include its line terminator; [`str::lines`] strips it.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found if the line
/// does not match the format.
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
        .parse::<Level>()
        .map_err(|_| ParseError::UnknownLevel(level.to_owned()))?;

    let (target, message) = split_field(rest.ok_or(ParseError::MissingTarget)?);
    if target.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| ParseError::UnterminatedTarget(target.to_owned()))?;
    if target.is_empty() {
        return Err(ParseError::EmptyTarget);
    }
    let message = message.ok_or(ParseError::MissingMessageSeparator)?;

    Ok(Record {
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

    #[test]
    fn parses_example_line() {
        let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms");
        assert_eq!(
            record,
            Ok(Record {
                timestamp: "2026-11-21T10:00:00Z",
                level: Level::Info,
                target: "http.server",
                message: "request served in 12ms",
            })
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("t {level} app: hi");
            assert_eq!(parse_line(&line).map(|r| r.level), Ok(level));
        }
    }

    #[test]
    fn accepts_empty_message() {
        let record = parse_line("t WARN app: ").unwrap();
        assert_eq!(record.target, "app");
        assert_eq!(record.message, "");
    }

    #[test]
    fn keeps_message_verbatim() {
        let record = parse_line("t ERROR app:  two  spaces: and colons: ").unwrap();
        assert_eq!(record.message, " two  spaces: and colons: ");
    }

    #[test]
    fn allows_colons_inside_target() {
        let record = parse_line("t DEBUG app::db: connected").unwrap();
        assert_eq!(record.target, "app::db");
        assert_eq!(record.message, "connected");
    }

    #[test]
    fn treats_timestamp_as_opaque_token() {
        let record = parse_line("not-a-real-time TRACE x: y").unwrap();
        assert_eq!(record.timestamp, "not-a-real-time");
    }

    #[test]
    fn reports_malformed_lines() {
        let unknown = |s: &str| ParseError::UnknownLevel(s.to_owned());
        let unterminated = |s: &str| ParseError::UnterminatedTarget(s.to_owned());
        let cases = [
            ("", ParseError::Empty),
            (" INFO app: msg", ParseError::MissingTimestamp),
            ("2026-11-21T10:00:00Z", ParseError::MissingLevel),
            ("t ", ParseError::MissingLevel),
            ("t  INFO app: msg", ParseError::MissingLevel),
            ("t info app: msg", unknown("info")),
            ("t WARNING app: msg", unknown("WARNING")),
            ("t INFO", ParseError::MissingTarget),
            ("t INFO ", ParseError::MissingTarget),
            ("t INFO  app: msg", ParseError::MissingTarget),
            ("t INFO app msg", unterminated("app")),
            ("t INFO app", unterminated("app")),
            ("t INFO app:msg", unterminated("app:msg")),
            ("t INFO : msg", ParseError::EmptyTarget),
            ("t INFO app:", ParseError::MissingMessageSeparator),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_line(line), Err(expected), "line: {line:?}");
        }
    }

    #[test]
    fn error_messages_name_the_problem() {
        let err = parse_line("t LOUD app: msg").unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"unknown level "LOUD" (expected TRACE, DEBUG, INFO, WARN or ERROR)"#
        );
        let err = parse_line("t INFO app msg").unwrap_err();
        assert_eq!(err.to_string(), r#"target "app" is not followed by ':'"#);
    }
}
