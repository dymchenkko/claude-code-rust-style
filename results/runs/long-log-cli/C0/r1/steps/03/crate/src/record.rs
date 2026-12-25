//! Parsing of individual log lines into [`Record`]s.
//!
//! A well-formed line looks like:
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! i.e. `<timestamp> <LEVEL> <target>: <message>`, where the timestamp and
//! target contain no spaces, the level is one of the uppercase level names,
//! and the message is the rest of the line (possibly empty).

use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`)
/// severe, so `Level::Warn > Level::Info`.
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

    /// The name as it appears in log lines, e.g. `"WARN"`.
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
        f.pad(self.as_str())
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

    /// Parses a level name. Matching is exact: only uppercase names are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| UnknownLevel(s.to_string()))
    }
}

/// A successfully parsed log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The timestamp token, kept verbatim (it is not validated or parsed).
    pub timestamp: String,
    pub level: Level,
    /// The target, without the trailing `:`.
    pub target: String,
    /// Everything after `"<target>: "`; may be empty.
    pub message: String,
}

/// Why a line could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MalformedLine {
    /// The line is empty.
    Empty,
    /// The line starts with a space, so there is no timestamp.
    MissingTimestamp,
    /// Nothing follows the timestamp.
    MissingLevel,
    /// The level token is not a recognised level.
    UnknownLevel(String),
    /// Nothing (or an empty token) follows the level.
    MissingTarget,
    /// The token after the level does not end with `:`.
    MissingColon(String),
    /// The target is not followed by a space (the message separator).
    MissingSpaceAfterTarget,
}

impl fmt::Display for MalformedLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MalformedLine::Empty => f.write_str("empty line"),
            MalformedLine::MissingTimestamp => f.write_str("missing timestamp"),
            MalformedLine::MissingLevel => f.write_str("missing level after timestamp"),
            MalformedLine::UnknownLevel(level) => write!(f, "{}", UnknownLevel(level.clone())),
            MalformedLine::MissingTarget => f.write_str("missing target after level"),
            MalformedLine::MissingColon(token) => {
                write!(f, "target {token:?} is not followed by ':'")
            }
            MalformedLine::MissingSpaceAfterTarget => {
                f.write_str("missing space between target and message")
            }
        }
    }
}

impl std::error::Error for MalformedLine {}

/// Parses one log line of the form `<timestamp> <LEVEL> <target>: <message>`.
///
/// A single trailing line terminator (`"\n"` or `"\r\n"`) is ignored, so lines
/// may be passed with or without it. Otherwise the format is matched strictly:
/// fields are separated by exactly one space, and the level must be uppercase.
pub fn parse_line(line: &str) -> Result<Record, MalformedLine> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);

    if line.is_empty() {
        return Err(MalformedLine::Empty);
    }

    let (timestamp, rest) = line.split_once(' ').ok_or(MalformedLine::MissingLevel)?;
    if timestamp.is_empty() {
        return Err(MalformedLine::MissingTimestamp);
    }

    let (level, rest) = match rest.split_once(' ') {
        Some(split) => split,
        // No space after the level: either nothing at all, or a lone level token.
        None if rest.is_empty() => return Err(MalformedLine::MissingLevel),
        None => (rest, ""),
    };
    if level.is_empty() {
        // Two consecutive spaces after the timestamp.
        return Err(MalformedLine::MissingLevel);
    }
    let level: Level = level
        .parse()
        .map_err(|UnknownLevel(s)| MalformedLine::UnknownLevel(s))?;

    let (target_token, message) = match rest.split_once(' ') {
        Some((token, message)) => (token, Some(message)),
        None => (rest, None),
    };
    if target_token.is_empty() {
        return Err(MalformedLine::MissingTarget);
    }
    let target = target_token
        .strip_suffix(':')
        .ok_or_else(|| MalformedLine::MissingColon(target_token.to_string()))?;
    if target.is_empty() {
        return Err(MalformedLine::MissingTarget);
    }
    let message = message.ok_or(MalformedLine::MissingSpaceAfterTarget)?;

    Ok(Record {
        timestamp: timestamp.to_string(),
        level,
        target: target.to_string(),
        message: message.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(line: &str) -> Record {
        parse_line(line).unwrap_or_else(|e| panic!("{line:?} should parse, got: {e}"))
    }

    fn err(line: &str) -> MalformedLine {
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
                timestamp: "2026-11-21T10:00:00Z".into(),
                level: Level::Info,
                target: "http.server".into(),
                message: "request served in 12ms".into(),
            }
        );
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let r = ok(&format!("ts {level} t: m"));
            assert_eq!(r.level, level);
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
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
        assert!("info".parse::<Level>().is_err());
        assert!("WARNING".parse::<Level>().is_err());
    }

    #[test]
    fn empty_message_is_allowed() {
        let r = ok("ts WARN db: ");
        assert_eq!(r.target, "db");
        assert_eq!(r.message, "");
    }

    #[test]
    fn message_keeps_inner_and_trailing_spaces_and_colons() {
        let r = ok("ts ERROR app:  a: b  c ");
        assert_eq!(r.target, "app");
        assert_eq!(r.message, " a: b  c ");
    }

    #[test]
    fn target_may_contain_colons() {
        let r = ok("ts DEBUG my_crate::module: hi");
        assert_eq!(r.target, "my_crate::module");
        assert_eq!(r.message, "hi");
    }

    #[test]
    fn timestamp_is_any_token() {
        assert_eq!(ok("whenever INFO t: m").timestamp, "whenever");
    }

    #[test]
    fn trailing_newline_is_ignored() {
        assert_eq!(ok("ts INFO t: m\n").message, "m");
        assert_eq!(ok("ts INFO t: m\r\n").message, "m");
        assert_eq!(ok("ts INFO t: \n").message, "");
    }

    #[test]
    fn rejects_empty_line() {
        assert_eq!(err(""), MalformedLine::Empty);
        assert_eq!(err("\n"), MalformedLine::Empty);
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert_eq!(err(" INFO t: m"), MalformedLine::MissingTimestamp);
    }

    #[test]
    fn rejects_missing_level() {
        assert_eq!(err("ts"), MalformedLine::MissingLevel);
        assert_eq!(err("ts "), MalformedLine::MissingLevel);
        assert_eq!(err("ts  INFO t: m"), MalformedLine::MissingLevel);
    }

    #[test]
    fn rejects_unknown_level() {
        assert_eq!(
            err("ts info t: m"),
            MalformedLine::UnknownLevel("info".into())
        );
        assert_eq!(
            err("ts FATAL t: m"),
            MalformedLine::UnknownLevel("FATAL".into())
        );
    }

    #[test]
    fn rejects_missing_target() {
        assert_eq!(err("ts INFO"), MalformedLine::MissingTarget);
        assert_eq!(err("ts INFO "), MalformedLine::MissingTarget);
        assert_eq!(err("ts INFO  t: m"), MalformedLine::MissingTarget);
        assert_eq!(err("ts INFO : m"), MalformedLine::MissingTarget);
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(
            err("ts INFO target message"),
            MalformedLine::MissingColon("target".into())
        );
        assert_eq!(
            err("ts INFO target"),
            MalformedLine::MissingColon("target".into())
        );
        // Space before the colon.
        assert_eq!(
            err("ts INFO target : m"),
            MalformedLine::MissingColon("target".into())
        );
    }

    #[test]
    fn rejects_target_not_followed_by_space() {
        assert_eq!(err("ts INFO t:"), MalformedLine::MissingSpaceAfterTarget);
        assert_eq!(
            err("ts INFO t:m"),
            MalformedLine::MissingColon("t:m".into())
        );
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            err("ts info t: m").to_string(),
            "unknown level \"info\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            err("ts INFO t:").to_string(),
            "missing space between target and message"
        );
    }
}
