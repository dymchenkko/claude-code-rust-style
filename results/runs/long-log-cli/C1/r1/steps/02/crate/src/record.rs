//! Parsing of individual log lines into records.

use std::error::Error;
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// A single parsed log line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRecord {
    /// The timestamp token, exactly as it appeared in the line.
    pub timestamp: String,
    /// The severity of the record.
    pub level: Level,
    /// The component that emitted the record, without the trailing `:`.
    pub target: String,
    /// The free-form message; may be empty.
    pub message: String,
}

/// The reason a line could not be parsed as a [`LogRecord`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseLineError {
    /// The line is empty.
    EmptyLine,
    /// The line starts with a space, so there is no timestamp.
    EmptyTimestamp,
    /// The line ends after the timestamp.
    MissingLevel,
    /// The level is not one of the recognized names.
    InvalidLevel(ParseLevelError),
    /// The line ends after the level.
    MissingTarget,
    /// The target is not followed by `:`.
    MissingTargetColon {
        /// The token found where `target:` was expected.
        token: String,
    },
    /// There is a `:` where the target was expected, but no target name.
    EmptyTarget,
    /// The `target:` is not followed by a space and a message.
    MissingMessageSeparator,
}

impl fmt::Display for ParseLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseLineError::EmptyLine => f.write_str("line is empty"),
            ParseLineError::EmptyTimestamp => {
                f.write_str("line starts with a space instead of a timestamp")
            }
            ParseLineError::MissingLevel => {
                f.write_str("line ends after the timestamp; expected a level")
            }
            ParseLineError::InvalidLevel(err) => err.fmt(f),
            ParseLineError::MissingTarget => {
                f.write_str("line ends after the level; expected a target")
            }
            ParseLineError::MissingTargetColon { token } => {
                write!(f, "target {token:?} is not followed by ':'")
            }
            ParseLineError::EmptyTarget => f.write_str("target is empty"),
            ParseLineError::MissingMessageSeparator => {
                f.write_str("expected a space after the target's ':'")
            }
        }
    }
}

impl Error for ParseLineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ParseLineError::InvalidLevel(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ParseLevelError> for ParseLineError {
    fn from(err: ParseLevelError) -> Self {
        ParseLineError::InvalidLevel(err)
    }
}

/// Parses one log line of the form
/// `<timestamp> <LEVEL> <target>: <message>`.
///
/// Fields are separated by exactly one space. The timestamp and target may
/// not contain spaces, the level must be one of `TRACE`, `DEBUG`, `INFO`,
/// `WARN` or `ERROR`, and the message is the rest of the line (possibly
/// empty, possibly containing spaces). The target may itself contain `:`
/// (e.g. `app::db:`); only the final `:` is the separator.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines
/// read with [`std::io::BufRead::read_line`] can be passed in directly.
///
/// # Errors
///
/// Returns a [`ParseLineError`] describing why the line is malformed.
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
pub fn parse_line(line: &str) -> Result<LogRecord, ParseLineError> {
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(ParseLineError::EmptyLine);
    }

    let (timestamp, rest) = line.split_once(' ').ok_or(ParseLineError::MissingLevel)?;
    if timestamp.is_empty() {
        return Err(ParseLineError::EmptyTimestamp);
    }

    let (level, rest) = match rest.split_once(' ') {
        Some((level, rest)) => (level.parse::<Level>()?, rest),
        None => {
            // Report a bad level in preference to the missing target.
            rest.parse::<Level>()?;
            return Err(ParseLineError::MissingTarget);
        }
    };

    let (target_token, message) = match rest.split_once(' ') {
        Some((token, message)) => (token, Some(message)),
        None => (rest, None),
    };
    let target =
        target_token
            .strip_suffix(':')
            .ok_or_else(|| ParseLineError::MissingTargetColon {
                token: target_token.to_owned(),
            })?;
    if target.is_empty() {
        return Err(ParseLineError::EmptyTarget);
    }
    let message = message.ok_or(ParseLineError::MissingMessageSeparator)?;

    Ok(LogRecord {
        timestamp: timestamp.to_owned(),
        level,
        target: target.to_owned(),
        message: message.to_owned(),
    })
}

/// Removes one trailing `\n` or `\r\n`, if present.
fn strip_line_terminator(line: &str) -> &str {
    match line.strip_suffix('\n') {
        Some(line) => line.strip_suffix('\r').unwrap_or(line),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(timestamp: &str, level: Level, target: &str, message: &str) -> LogRecord {
        LogRecord {
            timestamp: timestamp.to_owned(),
            level,
            target: target.to_owned(),
            message: message.to_owned(),
        }
    }

    #[test]
    fn parses_example_line() {
        assert_eq!(
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms"),
            Ok(record(
                "2026-11-21T10:00:00Z",
                Level::Info,
                "http.server",
                "request served in 12ms",
            ))
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("t {level} x: m");
            assert_eq!(parse_line(&line).unwrap().level, level);
        }
    }

    #[test]
    fn accepts_empty_message() {
        assert_eq!(
            parse_line("2026-11-21T10:00:00Z WARN db: "),
            Ok(record("2026-11-21T10:00:00Z", Level::Warn, "db", ""))
        );
    }

    #[test]
    fn keeps_message_whitespace_verbatim() {
        let parsed = parse_line("t ERROR db:   two  leading spaces and trailing ").unwrap();
        assert_eq!(parsed.message, "  two  leading spaces and trailing ");
    }

    #[test]
    fn message_may_contain_colons() {
        let parsed = parse_line("t ERROR db: error: connection refused: 10.0.0.1:5432").unwrap();
        assert_eq!(parsed.target, "db");
        assert_eq!(parsed.message, "error: connection refused: 10.0.0.1:5432");
    }

    #[test]
    fn target_may_contain_colons() {
        let parsed = parse_line("t DEBUG app::db::pool: acquired").unwrap();
        assert_eq!(parsed.target, "app::db::pool");
        assert_eq!(parsed.message, "acquired");
    }

    #[test]
    fn timestamp_is_any_token_without_spaces() {
        let parsed = parse_line("not-a-real-time INFO x: m").unwrap();
        assert_eq!(parsed.timestamp, "not-a-real-time");
    }

    #[test]
    fn strips_one_trailing_line_terminator() {
        let expected = Ok(record("t", Level::Info, "x", "m"));
        assert_eq!(parse_line("t INFO x: m\n"), expected);
        assert_eq!(parse_line("t INFO x: m\r\n"), expected);
        assert_eq!(parse_line("t INFO x: m\n\n").unwrap().message, "m\n");
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(parse_line(""), Err(ParseLineError::EmptyLine));
        assert_eq!(parse_line("\n"), Err(ParseLineError::EmptyLine));
    }

    #[test]
    fn rejects_leading_space() {
        assert_eq!(
            parse_line(" t INFO x: m"),
            Err(ParseLineError::EmptyTimestamp)
        );
    }

    #[test]
    fn rejects_line_with_only_timestamp() {
        assert_eq!(
            parse_line("2026-11-21T10:00:00Z"),
            Err(ParseLineError::MissingLevel)
        );
    }

    #[test]
    fn rejects_unknown_level() {
        let err = parse_line("t FATAL x: m").unwrap_err();
        let ParseLineError::InvalidLevel(level_err) = &err else {
            panic!("unexpected error: {err:?}");
        };
        assert_eq!(level_err.input(), "FATAL");
        assert!(err.source().is_some());
    }

    #[test]
    fn rejects_lowercase_level() {
        assert!(matches!(
            parse_line("t info x: m"),
            Err(ParseLineError::InvalidLevel(_))
        ));
    }

    #[test]
    fn rejects_double_space_between_fields() {
        // An empty level token.
        assert!(matches!(
            parse_line("t  INFO x: m"),
            Err(ParseLineError::InvalidLevel(_))
        ));
        // An empty target token.
        assert_eq!(
            parse_line("t INFO  x: m"),
            Err(ParseLineError::MissingTargetColon {
                token: String::new()
            })
        );
    }

    #[test]
    fn rejects_line_ending_after_level() {
        assert_eq!(parse_line("t INFO"), Err(ParseLineError::MissingTarget));
    }

    #[test]
    fn reports_bad_level_before_missing_target() {
        assert!(matches!(
            parse_line("t NOPE"),
            Err(ParseLineError::InvalidLevel(_))
        ));
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            parse_line("t INFO http.server request served"),
            Err(ParseLineError::MissingTargetColon {
                token: "http.server".to_owned()
            })
        );
        assert_eq!(
            parse_line("t INFO http.server"),
            Err(ParseLineError::MissingTargetColon {
                token: "http.server".to_owned()
            })
        );
    }

    #[test]
    fn rejects_space_before_colon() {
        assert_eq!(
            parse_line("t INFO http.server : m"),
            Err(ParseLineError::MissingTargetColon {
                token: "http.server".to_owned()
            })
        );
    }

    #[test]
    fn rejects_empty_target() {
        assert_eq!(parse_line("t INFO : m"), Err(ParseLineError::EmptyTarget));
    }

    #[test]
    fn rejects_missing_space_after_colon() {
        assert_eq!(
            parse_line("t INFO x:"),
            Err(ParseLineError::MissingMessageSeparator)
        );
        assert_eq!(
            parse_line("t INFO x:m"),
            Err(ParseLineError::MissingTargetColon {
                token: "x:m".to_owned()
            })
        );
    }

    #[test]
    fn error_messages_are_descriptive() {
        let cases = [
            ("", "line is empty"),
            (" t", "line starts with a space instead of a timestamp"),
            ("t", "line ends after the timestamp; expected a level"),
            (
                "t info x: m",
                "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            ),
            ("t INFO", "line ends after the level; expected a target"),
            ("t INFO x m", "target \"x\" is not followed by ':'"),
            ("t INFO : m", "target is empty"),
            ("t INFO x:", "expected a space after the target's ':'"),
        ];
        for (line, expected) in cases {
            assert_eq!(
                parse_line(line).unwrap_err().to_string(),
                expected,
                "{line:?}"
            );
        }
    }
}
