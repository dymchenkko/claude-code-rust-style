//! Summarize application log files.
//!
//! A log line has the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! for example `2026-11-21T10:00:00Z INFO http.server: request served in 12ms`.
//! Use [`parse_line`] to turn one line into a [`Record`], and [`Summary`] to
//! count the records in whole files.

use std::fmt;
use std::str::FromStr;

pub mod cli;
mod files;
mod filter;
mod summary;

pub use files::{
    FileError, FilesSummary, default_threads, summarize_file, summarize_files, summarize_reader,
};
pub use filter::Filter;
pub use summary::Summary;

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

    /// Parses a level name ignoring ASCII case, so `"warn"`, `"Warn"` and
    /// `"WARN"` are all accepted. Use this for user input; log lines themselves
    /// must use the uppercase form (see [`FromStr`]).
    pub fn parse_ignore_case(s: &str) -> Result<Level, UnknownLevel> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| UnknownLevel(s.to_owned()))
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a string is not one of the uppercase level names.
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

    /// Parses an exact, uppercase level name (`"info"` is rejected).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| UnknownLevel(s.to_owned()))
    }
}

/// One parsed log line. The fields borrow from the input line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    pub timestamp: &'a str,
    pub level: Level,
    pub target: &'a str,
    /// Everything after `<target>: `; may be empty.
    pub message: &'a str,
}

/// Why a line could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp, or more than one space separates it from the level.
    MissingLevel,
    /// The level field is not one of the recognised level names.
    UnknownLevel(UnknownLevel),
    /// Nothing follows the level, or more than one space separates it from the target.
    MissingTarget,
    /// The target is not followed directly by `:`.
    MissingColon,
    /// The target is empty (the field is just `:`).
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
            ParseError::UnknownLevel(e) => e.fmt(f),
            ParseError::MissingTarget => f.write_str("missing target after level"),
            ParseError::MissingColon => f.write_str("target is not followed by ':'"),
            ParseError::EmptyTarget => f.write_str("target is empty"),
            ParseError::MissingMessageSeparator => {
                f.write_str("missing space between 'target:' and message")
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

/// Splits off the next space-delimited field, returning it and the remainder
/// after the single separating space (if there is one).
fn next_field(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((field, rest)) => (field, Some(rest)),
        None => (s, None),
    }
}

/// Parses a single log line (without its trailing newline).
///
/// Fields are separated by exactly one space; the message is the rest of the
/// line taken verbatim, so it may be empty or contain any characters.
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
    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let (timestamp, rest) = next_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::MissingTimestamp);
    }
    let rest = rest.ok_or(ParseError::MissingLevel)?;

    let (level, rest) = next_field(rest);
    if level.is_empty() {
        return Err(ParseError::MissingLevel);
    }
    let level: Level = level.parse()?;
    let rest = rest.ok_or(ParseError::MissingTarget)?;

    // The target field runs up to the next space and must end in ':'. Stripping
    // only that trailing ':' keeps targets such as `app::db` intact.
    let (target_field, message) = next_field(rest);
    if target_field.is_empty() {
        return Err(ParseError::MissingTarget);
    }
    let target = target_field
        .strip_suffix(':')
        .ok_or(ParseError::MissingColon)?;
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

    const TS: &str = "2026-11-21T10:00:00Z";

    #[test]
    fn parses_example_line() {
        let r =
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
        assert_eq!(
            r,
            Record {
                timestamp: TS,
                level: Level::Info,
                target: "http.server",
                message: "request served in 12ms",
            }
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("{TS} {level} t: m");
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
    fn level_round_trips_through_display_and_from_str() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn parse_ignore_case_accepts_any_case() {
        assert_eq!(Level::parse_ignore_case("warn"), Ok(Level::Warn));
        assert_eq!(Level::parse_ignore_case("Warn"), Ok(Level::Warn));
        assert_eq!(Level::parse_ignore_case("ERROR"), Ok(Level::Error));
        assert_eq!(
            Level::parse_ignore_case("warning"),
            Err(UnknownLevel("warning".to_owned()))
        );
        assert!(Level::parse_ignore_case("").is_err());
    }

    #[test]
    fn empty_message_is_allowed() {
        let line = format!("{TS} WARN app: ");
        let r = parse_line(&line).unwrap();
        assert_eq!(r.target, "app");
        assert_eq!(r.message, "");
    }

    #[test]
    fn message_is_taken_verbatim() {
        let line = format!("{TS} ERROR db:  two  spaces: and colons ");
        let r = parse_line(&line).unwrap();
        assert_eq!(r.message, " two  spaces: and colons ");
    }

    #[test]
    fn target_may_contain_colons() {
        let line = format!("{TS} DEBUG app::db::pool: acquired");
        let r = parse_line(&line).unwrap();
        assert_eq!(r.target, "app::db::pool");
        assert_eq!(r.message, "acquired");
    }

    #[test]
    fn timestamp_is_any_token() {
        let r = parse_line("1732183200 TRACE t: m").unwrap();
        assert_eq!(r.timestamp, "1732183200");
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(parse_line(""), Err(ParseError::Empty));
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(parse_line(" INFO t: m"), Err(ParseError::MissingTimestamp));
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(parse_line(TS), Err(ParseError::MissingLevel));
        assert_eq!(parse_line(&format!("{TS} ")), Err(ParseError::MissingLevel));
        assert_eq!(
            parse_line(&format!("{TS}  INFO t: m")),
            Err(ParseError::MissingLevel)
        );
    }

    #[test]
    fn rejects_unknown_or_lowercase_level() {
        for bad in ["info", "Info", "WARNING", "FATAL"] {
            assert_eq!(
                parse_line(&format!("{TS} {bad} t: m")),
                Err(ParseError::UnknownLevel(UnknownLevel(bad.to_owned()))),
                "level {bad:?}"
            );
        }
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
            parse_line(&format!("{TS} INFO  t: m")),
            Err(ParseError::MissingTarget)
        );
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            parse_line(&format!("{TS} INFO target message")),
            Err(ParseError::MissingColon)
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO target")),
            Err(ParseError::MissingColon)
        );
        // Space before the colon: the target field is "target", not "target:".
        assert_eq!(
            parse_line(&format!("{TS} INFO target : m")),
            Err(ParseError::MissingColon)
        );
    }

    #[test]
    fn rejects_empty_target() {
        assert_eq!(
            parse_line(&format!("{TS} INFO : m")),
            Err(ParseError::EmptyTarget)
        );
    }

    #[test]
    fn rejects_missing_space_after_colon() {
        assert_eq!(
            parse_line(&format!("{TS} INFO target:")),
            Err(ParseError::MissingMessageSeparator)
        );
        // "target:message" is one field that does not end in ':'.
        assert_eq!(
            parse_line(&format!("{TS} INFO target:message")),
            Err(ParseError::MissingColon)
        );
    }

    #[test]
    fn errors_describe_the_reason() {
        let err = parse_line(&format!("{TS} info t: m")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO t")).unwrap_err().to_string(),
            "target is not followed by ':'"
        );
    }
}
