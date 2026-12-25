//! Summarize application log files.
//!
//! Log lines have the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! for example `2026-11-21T10:00:00Z INFO http.server: request served in 12ms`.
//! Use [`parse_line`] to turn one line into a [`Record`].

use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`) severe.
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

    /// The level as it appears in a log line, e.g. `"WARN"`.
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

/// Error returned when a string is not one of the exact uppercase level names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLevel(pub String);

impl fmt::Display for UnknownLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level `{}` (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.0
        )
    }
}

impl std::error::Error for UnknownLevel {}

impl FromStr for Level {
    type Err = UnknownLevel;

    /// Parses the exact uppercase level name; `"info"` or `"Info"` are rejected.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| UnknownLevel(s.to_owned()))
    }
}

/// One parsed log line. The string fields borrow from the input line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    pub timestamp: &'a str,
    pub level: Level,
    /// The target without its trailing `:`.
    pub target: &'a str,
    /// Everything after `<target>: `, verbatim; may be empty.
    pub message: &'a str,
}

/// Why a line is malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp (or it is followed by two spaces).
    MissingLevel,
    /// The level field is not one of the exact uppercase level names.
    InvalidLevel(String),
    /// Nothing follows the level (or it is followed by two spaces).
    MissingTarget,
    /// The target field does not end with `:`. Holds the field as found.
    UnterminatedTarget(String),
    /// The target field is just `:`.
    EmptyTarget,
    /// The `<target>:` is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("empty line"),
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::InvalidLevel(level) => {
                write!(f, "{}", UnknownLevel(level.clone()))
            }
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::UnterminatedTarget(field) => {
                write!(f, "expected target followed by `:`, found `{field}`")
            }
            ParseError::EmptyTarget => f.write_str("empty target before `:`"),
            ParseError::MissingMessageSeparator => {
                f.write_str("expected a space after `<target>:`")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Splits off the text up to the first space. Returns the field and, if a
/// space was found, the text after it.
fn split_field(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((field, rest)) => (field, Some(rest)),
        None => (s, None),
    }
}

/// Parses one log line of the form `<timestamp> <LEVEL> <target>: <message>`.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines
/// read with or without their ending parse the same way. Fields are separated
/// by exactly one space; any additional spaces after `<target>: ` belong to
/// the message.
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = match line.strip_suffix('\n') {
        Some(l) => l.strip_suffix('\r').unwrap_or(l),
        None => line,
    };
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
    let level: Level = level
        .parse()
        .map_err(|UnknownLevel(s)| ParseError::InvalidLevel(s))?;
    let rest = rest.ok_or(ParseError::MissingTarget)?;

    let (target_field, message) = split_field(rest);
    if target_field.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target_field
        .strip_suffix(':')
        .ok_or_else(|| ParseError::UnterminatedTarget(target_field.to_owned()))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(line: &str) -> Record<'_> {
        parse_line(line).unwrap_or_else(|e| panic!("{line:?} should parse, got: {e}"))
    }

    fn err(line: &str) -> ParseError {
        match parse_line(line) {
            Ok(r) => panic!("{line:?} should be malformed, got {r:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn parses_example_line() {
        assert_eq!(
            ok("2026-11-21T10:00:00Z INFO http.server: request served in 12ms"),
            Record {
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
            let line = format!("t {level} x: m");
            assert_eq!(ok(&line).level, level);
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
        assert!("info".parse::<Level>().is_err());
        assert!("Warn".parse::<Level>().is_err());
        assert!("WARNING".parse::<Level>().is_err());
    }

    #[test]
    fn empty_message_is_allowed() {
        let r = ok("t WARN db: ");
        assert_eq!(r.target, "db");
        assert_eq!(r.message, "");
    }

    #[test]
    fn message_is_kept_verbatim() {
        assert_eq!(ok("t INFO a: b: c:  d ").message, "b: c:  d ");
        assert_eq!(ok("t INFO a:  leading").message, " leading");
        assert_eq!(ok("t INFO a: \ttab").message, "\ttab");
    }

    #[test]
    fn target_may_contain_colons_and_other_symbols() {
        assert_eq!(ok("t DEBUG logsum::parser: x").target, "logsum::parser");
        assert_eq!(ok("t DEBUG a::: x").target, "a::");
        assert_eq!(ok("t DEBUG http/v2-[1]: x").target, "http/v2-[1]");
    }

    #[test]
    fn timestamp_is_any_token_without_spaces() {
        assert_eq!(ok("whenever ERROR x: m").timestamp, "whenever");
        assert_eq!(ok("1700000000.123 ERROR x: m").timestamp, "1700000000.123");
    }

    #[test]
    fn trailing_line_terminator_is_ignored() {
        assert_eq!(ok("t INFO a: msg\n").message, "msg");
        assert_eq!(ok("t INFO a: msg\r\n").message, "msg");
        assert_eq!(ok("t INFO a: \n").message, "");
        assert_eq!(err("\n"), ParseError::Empty);
        assert_eq!(err("\r\n"), ParseError::Empty);
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(err(""), ParseError::Empty);
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(err(" INFO a: m"), ParseError::MissingTimestamp);
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(err("2026-11-21T10:00:00Z"), ParseError::MissingLevel);
        assert_eq!(err("t "), ParseError::MissingLevel);
        assert_eq!(err("t  INFO a: m"), ParseError::MissingLevel);
    }

    #[test]
    fn rejects_invalid_level() {
        assert_eq!(err("t info a: m"), ParseError::InvalidLevel("info".into()));
        assert_eq!(err("t WARNING a: m"), ParseError::InvalidLevel("WARNING".into()));
        assert_eq!(err("t FATAL"), ParseError::InvalidLevel("FATAL".into()));
        assert_eq!(err("t INFO: m"), ParseError::InvalidLevel("INFO:".into()));
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(err("t INFO"), ParseError::MissingTarget);
        assert_eq!(err("t INFO "), ParseError::MissingTarget);
        assert_eq!(err("t INFO  a: m"), ParseError::MissingTarget);
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            err("t INFO server started"),
            ParseError::UnterminatedTarget("server".into())
        );
        assert_eq!(
            err("t INFO a :m"),
            ParseError::UnterminatedTarget("a".into())
        );
        assert_eq!(
            err("t INFO a:m"),
            ParseError::UnterminatedTarget("a:m".into())
        );
        assert_eq!(err("t INFO a"), ParseError::UnterminatedTarget("a".into()));
    }

    #[test]
    fn rejects_empty_target() {
        assert_eq!(err("t INFO : m"), ParseError::EmptyTarget);
    }

    #[test]
    fn rejects_missing_space_after_target() {
        assert_eq!(err("t INFO a:"), ParseError::MissingMessageSeparator);
        assert_eq!(err("t INFO a:\n"), ParseError::MissingMessageSeparator);
    }

    #[test]
    fn errors_have_readable_reasons() {
        assert_eq!(
            err("t info a: m").to_string(),
            "unknown level `info` (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            err("t INFO a:m").to_string(),
            "expected target followed by `:`, found `a:m`"
        );
        assert_eq!(err("").to_string(), "empty line");
    }
}
