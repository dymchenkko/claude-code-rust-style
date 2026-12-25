//! Parsing of individual log lines.

use std::error::Error;
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// A single parsed log line.
///
/// The string fields borrow from the line that was parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// The timestamp token, exactly as written. It is not validated.
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target (e.g. a module path), without the trailing `:`.
    pub target: &'a str,
    /// The rest of the line after the target. May be empty.
    pub message: &'a str,
}

/// The reason a line could not be parsed as a log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseLineError {
    /// The line does not start with a timestamp (it is empty or starts with a
    /// space).
    MissingTimestamp,
    /// The timestamp is not followed by a single space and a level.
    MissingLevel,
    /// The level field is not one of the recognized level names.
    UnknownLevel(ParseLevelError),
    /// The level is not followed by a single space and a target.
    MissingTarget,
    /// The target is not directly followed by `:`.
    MissingColon,
    /// The `:` after the target is not preceded by a target name.
    EmptyTarget,
    /// The `:` after the target is not followed by a space.
    MissingSpaceAfterColon,
}

impl fmt::Display for ParseLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseLineError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseLineError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseLineError::UnknownLevel(err) => err.fmt(f),
            ParseLineError::MissingTarget => f.write_str("missing target after level"),
            ParseLineError::MissingColon => f.write_str("target is not followed by ':'"),
            ParseLineError::EmptyTarget => f.write_str("target is empty"),
            ParseLineError::MissingSpaceAfterColon => f.write_str("missing space after target ':'"),
        }
    }
}

impl Error for ParseLineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ParseLineError::UnknownLevel(err) => Some(err),
            _ => None,
        }
    }
}

/// Parses one log line of the form
///
/// ```text
/// <timestamp> <LEVEL> <target>: <message>
/// ```
///
/// Fields are separated by exactly one space. The timestamp and target may
/// not contain spaces; the target may contain `:` (e.g. `app::db`), and only
/// the final `:` of the target field is treated as the separator. The message
/// is the rest of the line and may be empty, but the space after the `:` is
/// still required.
///
/// `line` should not include a line terminator; [`str::lines`] already strips
/// both `\n` and `\r\n`.
///
/// # Errors
///
/// Returns a [`ParseLineError`] describing why the line is malformed.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record =
///     parse_line("2026-11-21T10:00:00Z INFO http.server: request served")
///         .unwrap();
/// assert_eq!(record.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(record.level, Level::Info);
/// assert_eq!(record.target, "http.server");
/// assert_eq!(record.message, "request served");
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseLineError> {
    let mut fields = line.splitn(4, ' ');

    // `splitn` always yields at least one (possibly empty) field.
    let timestamp = fields.next().unwrap_or_default();
    if timestamp.is_empty() {
        return Err(ParseLineError::MissingTimestamp);
    }

    let level = match fields.next() {
        Some(level) if !level.is_empty() => level,
        _ => return Err(ParseLineError::MissingLevel),
    };
    let level = level.parse().map_err(ParseLineError::UnknownLevel)?;

    let target = match fields.next() {
        Some(target) if !target.is_empty() => target,
        _ => return Err(ParseLineError::MissingTarget),
    };
    let target = target
        .strip_suffix(':')
        .ok_or(ParseLineError::MissingColon)?;
    if target.is_empty() {
        return Err(ParseLineError::EmptyTarget);
    }

    let message = fields
        .next()
        .ok_or(ParseLineError::MissingSpaceAfterColon)?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unknown_level(input: &str) -> ParseLineError {
        ParseLineError::UnknownLevel(input.parse::<Level>().unwrap_err())
    }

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
        let cases = [
            ("TRACE", Level::Trace),
            ("DEBUG", Level::Debug),
            ("INFO", Level::Info),
            ("WARN", Level::Warn),
            ("ERROR", Level::Error),
        ];
        for (name, level) in cases {
            let line = format!("t {name} x: m");
            assert_eq!(parse_line(&line).unwrap().level, level, "{line}");
        }
    }

    #[test]
    fn accepts_empty_message() {
        let record = parse_line("t WARN x: ").unwrap();
        assert_eq!(record.message, "");
    }

    #[test]
    fn keeps_message_verbatim() {
        let record = parse_line("t INFO x:  two  spaces: and colons ").unwrap();
        assert_eq!(record.message, " two  spaces: and colons ");
    }

    #[test]
    fn allows_colons_in_target() {
        let record = parse_line("t DEBUG app::db: connected").unwrap();
        assert_eq!(record.target, "app::db");
        assert_eq!(record.message, "connected");
    }

    #[test]
    fn treats_timestamp_as_opaque_token() {
        let record = parse_line("not-a-date ERROR x: boom").unwrap();
        assert_eq!(record.timestamp, "not-a-date");
    }

    #[test]
    fn rejects_malformed_lines() {
        let cases = [
            ("", ParseLineError::MissingTimestamp),
            (" t INFO x: m", ParseLineError::MissingTimestamp),
            ("t", ParseLineError::MissingLevel),
            ("t ", ParseLineError::MissingLevel),
            ("t  INFO x: m", ParseLineError::MissingLevel),
            ("t info x: m", unknown_level("info")),
            ("t WARNING x: m", unknown_level("WARNING")),
            ("t INFO", ParseLineError::MissingTarget),
            ("t INFO ", ParseLineError::MissingTarget),
            ("t INFO  x: m", ParseLineError::MissingTarget),
            ("t INFO x", ParseLineError::MissingColon),
            ("t INFO x m", ParseLineError::MissingColon),
            ("t INFO x : m", ParseLineError::MissingColon),
            ("t INFO : m", ParseLineError::EmptyTarget),
            ("t INFO x:", ParseLineError::MissingSpaceAfterColon),
            ("t INFO x:m", ParseLineError::MissingColon),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_line(line), Err(expected), "{line:?}");
        }
    }

    #[test]
    fn error_messages_describe_the_reason() {
        assert_eq!(
            parse_line("t info x: m").unwrap_err().to_string(),
            "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            parse_line("t INFO x m").unwrap_err().to_string(),
            "target is not followed by ':'"
        );
    }

    #[test]
    fn unknown_level_error_exposes_source() {
        let err = parse_line("t info x: m").unwrap_err();
        assert!(err.source().is_some());
        assert!(ParseLineError::MissingColon.source().is_none());
    }
}
