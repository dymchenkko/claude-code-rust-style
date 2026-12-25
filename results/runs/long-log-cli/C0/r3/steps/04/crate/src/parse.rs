//! Parsing of individual log lines.
//!
//! A well-formed line looks like:
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! i.e. `<timestamp> <LEVEL> <target>: <message>`, where the timestamp and
//! target contain no spaces, the level is one of the uppercase names `TRACE`,
//! `DEBUG`, `INFO`, `WARN` or `ERROR`, the fields are separated by exactly one
//! space, and the message is the rest of the line (possibly empty).

use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`)
/// severe, so `Level::Warn > Level::Info` holds.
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

    /// The level's name as it appears in log lines (e.g. `"WARN"`).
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
            "unknown level {:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.0
        )
    }
}

impl std::error::Error for UnknownLevel {}

impl FromStr for Level {
    type Err = UnknownLevel;

    /// Parses a level name. Matching is case-sensitive: only the uppercase
    /// forms are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| UnknownLevel(s.to_owned()))
    }
}

/// A successfully parsed log line. Fields borrow from the input line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    pub timestamp: &'a str,
    pub level: Level,
    pub target: &'a str,
    pub message: &'a str,
}

/// Why a line could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp.
    MissingLevel,
    /// The level field is not one of the known uppercase level names
    /// (this includes an empty level caused by a doubled space).
    UnknownLevel(UnknownLevel),
    /// Nothing follows the level.
    MissingTarget,
    /// The target field is not terminated by a `:` (holds the field as found).
    UnterminatedTarget(String),
    /// The target before the `:` is empty.
    EmptyTarget,
    /// The `target:` is not followed by a space.
    MissingMessageSeparator,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("empty line"),
            ParseError::MissingTimestamp => f.write_str("missing timestamp"),
            ParseError::MissingLevel => f.write_str("missing level after timestamp"),
            ParseError::UnknownLevel(e) => e.fmt(f),
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::UnterminatedTarget(t) => {
                write!(f, "target {t:?} is not followed by ':'")
            }
            ParseError::EmptyTarget => f.write_str("empty target before ':'"),
            ParseError::MissingMessageSeparator => {
                f.write_str("missing space between target ':' and message")
            }
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ParseError::UnknownLevel(e) => Some(e),
            _ => None,
        }
    }
}

impl From<UnknownLevel> for ParseError {
    fn from(e: UnknownLevel) -> Self {
        ParseError::UnknownLevel(e)
    }
}

/// Parses a single log line.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines
/// may be passed with or without it. The target may itself contain `:`
/// (e.g. `app::db:`); it runs up to the next space and must end in `:`.
///
/// ```
/// use logsum::{parse_line, Level};
///
/// let r = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
/// assert_eq!(r.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(r.level, Level::Info);
/// assert_eq!(r.target, "http.server");
/// assert_eq!(r.message, "request served in 12ms");
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = line
        .strip_suffix('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .unwrap_or(line);

    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let (timestamp, rest) = line.split_once(' ').ok_or(ParseError::MissingLevel)?;
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }

    let (level, rest) = rest.split_once(' ').ok_or_else(|| {
        // No space after the level field: either it's a bad level or the
        // target is missing. Report the more specific problem.
        match rest.parse::<Level>() {
            Ok(_) => ParseError::MissingTarget,
            Err(e) => e.into(),
        }
    })?;
    let level: Level = level.parse()?;

    let (target_field, message) = match rest.split_once(' ') {
        Some((t, m)) => (t, Some(m)),
        None => (rest, None),
    };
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

    const EXAMPLE: &str = "2026-11-21T10:00:00Z INFO http.server: request served in 12ms";

    fn err(line: &str) -> ParseError {
        parse_line(line).expect_err(line)
    }

    #[test]
    fn parses_example_line() {
        assert_eq!(
            parse_line(EXAMPLE),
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
            let line = format!("t {level} x: m");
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
    fn level_round_trips_through_strings() {
        for level in Level::ALL {
            assert_eq!(level.as_str().parse::<Level>(), Ok(level));
        }
        assert!("info".parse::<Level>().is_err());
        assert!("Warn".parse::<Level>().is_err());
        assert!("WARNING".parse::<Level>().is_err());
    }

    #[test]
    fn empty_message_is_allowed() {
        let r = parse_line("t WARN x: ").unwrap();
        assert_eq!(r.message, "");
    }

    #[test]
    fn message_keeps_inner_and_trailing_spaces_and_colons() {
        let r = parse_line("t ERROR x: a:  b: c ").unwrap();
        assert_eq!(r.message, "a:  b: c ");
    }

    #[test]
    fn target_may_contain_colons() {
        let r = parse_line("t DEBUG app::db::pool: acquired").unwrap();
        assert_eq!(r.target, "app::db::pool");
        assert_eq!(r.message, "acquired");
    }

    #[test]
    fn strips_one_line_terminator() {
        assert_eq!(parse_line(&format!("{EXAMPLE}\n")), parse_line(EXAMPLE));
        assert_eq!(parse_line(&format!("{EXAMPLE}\r\n")), parse_line(EXAMPLE));
        assert_eq!(parse_line("t INFO x: \n").unwrap().message, "");
        assert_eq!(err("\n"), ParseError::Empty);
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(err(""), ParseError::Empty);
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(err(" INFO x: m"), ParseError::MissingTimestamp);
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(err("2026-11-21T10:00:00Z"), ParseError::MissingLevel);
    }

    #[test]
    fn rejects_unknown_or_miscased_level() {
        assert_eq!(
            err("t info x: m"),
            ParseError::UnknownLevel(UnknownLevel("info".into()))
        );
        assert_eq!(
            err("t FATAL x: m"),
            ParseError::UnknownLevel(UnknownLevel("FATAL".into()))
        );
        assert_eq!(
            err("t BOGUS"),
            ParseError::UnknownLevel(UnknownLevel("BOGUS".into()))
        );
    }

    #[test]
    fn rejects_doubled_spaces() {
        // Double space after timestamp -> empty level.
        assert_eq!(
            err("t  INFO x: m"),
            ParseError::UnknownLevel(UnknownLevel(String::new()))
        );
        // Double space after level -> empty target.
        assert_eq!(err("t INFO  x: m"), ParseError::MissingTarget);
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(err("t INFO"), ParseError::MissingTarget);
        assert_eq!(err("t INFO "), ParseError::MissingTarget);
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            err("t INFO http.server request served"),
            ParseError::UnterminatedTarget("http.server".into())
        );
        assert_eq!(
            err("t INFO http.server"),
            ParseError::UnterminatedTarget("http.server".into())
        );
        // Space before the colon.
        assert_eq!(
            err("t INFO x : m"),
            ParseError::UnterminatedTarget("x".into())
        );
    }

    #[test]
    fn rejects_empty_target() {
        assert_eq!(err("t INFO : m"), ParseError::EmptyTarget);
    }

    #[test]
    fn rejects_missing_space_after_target() {
        assert_eq!(err("t INFO x:"), ParseError::MissingMessageSeparator);
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            err("t info x: m").to_string(),
            "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            err("t INFO x m").to_string(),
            "target \"x\" is not followed by ':'"
        );
    }
}
