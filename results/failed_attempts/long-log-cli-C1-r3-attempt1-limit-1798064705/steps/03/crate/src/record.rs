//! Parsing of individual log lines into [`Record`]s.
//!
//! A well-formed line has the shape
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! where fields are separated by exactly one space, the timestamp and target
//! contain no spaces, and the message is the (possibly empty) rest of the line.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Severity of a log record.
///
/// Variants are ordered from least to most severe, so comparisons such as
/// `level >= Level::Warn` work as expected.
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

    /// Returns the name of the level as written in log lines, e.g. `"WARN"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "TRACE",
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }

    /// Parses a level name. Only the exact uppercase names are accepted.
    fn from_name(name: &str) -> Option<Level> {
        match name {
            "TRACE" => Some(Level::Trace),
            "DEBUG" => Some(Level::Debug),
            "INFO" => Some(Level::Info),
            "WARN" => Some(Level::Warn),
            "ERROR" => Some(Level::Error),
            _ => None,
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `pad` honors width and alignment flags, e.g. `{:<5}`.
        f.pad(self.as_str())
    }
}

/// Parses a level name case-insensitively, e.g. `"warn"` or `"WARN"`.
///
/// This is meant for user input such as command-line flags; log lines
/// themselves must use the uppercase names (see [`parse_line`]).
impl FromStr for Level {
    type Err = ParseLevelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError(s.to_owned()))
    }
}

/// The error returned when parsing an unknown level name with [`str::parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError(String);

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level `{}`: expected one of TRACE, DEBUG, INFO, WARN or ERROR",
            self.0,
        )
    }
}

impl Error for ParseLevelError {}

/// A single parsed log line.
///
/// The string fields borrow from the line that was parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// The timestamp, exactly as written; it is not validated or interpreted.
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target (e.g. a module path), without the trailing `:`.
    pub target: &'a str,
    /// The message: everything after `<target>: `. May be empty.
    pub message: &'a str,
}

/// The reason a line could not be parsed as a [`Record`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space instead of a timestamp.
    MissingTimestamp,
    /// No level follows the timestamp (or more than one space precedes it).
    MissingLevel,
    /// The level field is not one of the recognized uppercase level names.
    InvalidLevel(String),
    /// No target follows the level (or more than one space precedes it), or
    /// the target before the `:` is empty.
    MissingTarget,
    /// The target field is not terminated by `:`. Holds the field as found.
    MissingTargetColon(String),
    /// The `:` after the target is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("line is empty"),
            ParseError::MissingTimestamp => {
                f.write_str("missing timestamp: line starts with a space")
            }
            ParseError::MissingLevel => f.write_str(
                "missing level: expected a single space and a level after the timestamp",
            ),
            ParseError::InvalidLevel(level) => write!(
                f,
                "invalid level `{level}`: expected one of TRACE, DEBUG, INFO, WARN or ERROR",
            ),
            ParseError::MissingTarget => {
                f.write_str("missing target: expected a single space and a target after the level")
            }
            ParseError::MissingTargetColon(field) => {
                write!(f, "target `{field}` is not terminated by `:`")
            }
            ParseError::MissingMessageSeparator => {
                f.write_str("missing space between `<target>:` and the message")
            }
        }
    }
}

impl Error for ParseError {}

/// Parses one log line into a [`Record`].
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines may
/// be passed with or without it. Apart from that, the line must match the
/// format exactly: fields are separated by exactly one space, and the `:`
/// after the target must be followed by a space even when the message is
/// empty.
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
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let (timestamp, rest) = split_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }

    let (level_field, rest) = split_field(rest.ok_or(ParseError::MissingLevel)?);
    if level_field.is_empty() {
        return Err(ParseError::MissingLevel);
    }
    let level = Level::from_name(level_field)
        .ok_or_else(|| ParseError::InvalidLevel(level_field.to_owned()))?;

    let (target_field, message) = split_field(rest.ok_or(ParseError::MissingTarget)?);
    if target_field.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target_field
        .strip_suffix(':')
        .ok_or_else(|| ParseError::MissingTargetColon(target_field.to_owned()))?;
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

/// Removes a single trailing `\n` or `\r\n`, if present.
fn strip_line_terminator(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

/// Splits `s` at its first space.
///
/// Returns the text before the space and the text after it, or all of `s`
/// and `None` if it contains no space.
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

    #[test]
    fn parses_example_line() {
        let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms");
        assert_eq!(
            record,
            Ok(Record {
                timestamp: TS,
                level: Level::Info,
                target: "http.server",
                message: "request served in 12ms",
            }),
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
            let line = format!("{TS} {name} app: hello");
            assert_eq!(parse_line(&line).map(|r| r.level), Ok(level), "{line}");
        }
    }

    #[test]
    fn levels_are_ordered_by_severity() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
    }

    #[test]
    fn level_display_matches_log_format() {
        assert_eq!(Level::Warn.to_string(), "WARN");
        assert_eq!(format!("[{:<5}]", Level::Info), "[INFO ]");
    }

    #[test]
    fn accepts_empty_message() {
        let line = format!("{TS} WARN app: ");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.target, "app");
        assert_eq!(record.message, "");
    }

    #[test]
    fn keeps_message_verbatim() {
        let line = format!("{TS} ERROR db: a:  b  : c ");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.message, "a:  b  : c ");
    }

    #[test]
    fn target_may_contain_colons() {
        let line = format!("{TS} DEBUG http::server: hi");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.target, "http::server");
        assert_eq!(record.message, "hi");
    }

    #[test]
    fn timestamp_is_any_token_without_spaces() {
        let record = parse_line("12345 INFO app: hi").unwrap();
        assert_eq!(record.timestamp, "12345");
    }

    #[test]
    fn ignores_trailing_line_terminator() {
        for line in [
            format!("{TS} INFO app: hi\n"),
            format!("{TS} INFO app: hi\r\n"),
        ] {
            assert_eq!(parse_line(&line).unwrap().message, "hi", "{line:?}");
        }
        assert_eq!(parse_line("\n"), Err(ParseError::Empty));
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(parse_line(""), Err(ParseError::Empty));
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(
            parse_line(" INFO app: hi"),
            Err(ParseError::MissingTimestamp),
        );
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(parse_line(TS), Err(ParseError::MissingLevel));
        assert_eq!(parse_line(&format!("{TS} ")), Err(ParseError::MissingLevel),);
        assert_eq!(
            parse_line(&format!("{TS}  INFO app: hi")),
            Err(ParseError::MissingLevel),
        );
    }

    #[test]
    fn rejects_invalid_level() {
        for name in ["info", "Info", "WARNING", "FATAL"] {
            assert_eq!(
                parse_line(&format!("{TS} {name} app: hi")),
                Err(ParseError::InvalidLevel(name.to_owned())),
            );
        }
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(
            parse_line(&format!("{TS} INFO")),
            Err(ParseError::MissingTarget),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO ")),
            Err(ParseError::MissingTarget),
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
            Err(ParseError::MissingTargetColon("app".to_owned())),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app")),
            Err(ParseError::MissingTargetColon("app".to_owned())),
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app:hi there")),
            Err(ParseError::MissingTargetColon("app:hi".to_owned())),
        );
    }

    #[test]
    fn rejects_colon_not_followed_by_space() {
        assert_eq!(
            parse_line(&format!("{TS} INFO app:")),
            Err(ParseError::MissingMessageSeparator),
        );
    }

    #[test]
    fn errors_describe_the_reason() {
        assert_eq!(
            ParseError::InvalidLevel("info".to_owned()).to_string(),
            "invalid level `info`: expected one of TRACE, DEBUG, INFO, WARN or ERROR",
        );
        assert_eq!(
            ParseError::MissingTargetColon("app".to_owned()).to_string(),
            "target `app` is not terminated by `:`",
        );
    }

    #[test]
    fn level_from_str_is_case_insensitive() {
        for level in Level::ALL {
            let name = level.as_str();
            assert_eq!(name.parse(), Ok(level));
            assert_eq!(name.to_lowercase().parse(), Ok(level));
        }
        assert_eq!("wArN".parse(), Ok(Level::Warn));
    }

    #[test]
    fn level_from_str_rejects_unknown_names() {
        for name in ["", "WARNING", "fatal", " warn"] {
            let error = name.parse::<Level>().unwrap_err();
            assert_eq!(error, ParseLevelError(name.to_owned()));
        }
        assert_eq!(
            "fatal".parse::<Level>().unwrap_err().to_string(),
            "unknown level `fatal`: expected one of TRACE, DEBUG, INFO, WARN or ERROR",
        );
    }

    #[test]
    fn parse_line_still_requires_uppercase_level() {
        assert_eq!(
            parse_line("ts warn app: hi"),
            Err(ParseError::InvalidLevel("warn".to_owned())),
        );
    }
}
