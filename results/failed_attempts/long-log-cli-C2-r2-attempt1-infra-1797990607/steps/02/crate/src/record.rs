//! Parsing of individual log lines.

use std::backtrace::Backtrace;
use std::fmt;

use crate::level::Level;

/// A single parsed log line.
///
/// Created by [`parse_line`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Record {
    timestamp: String,
    level: Level,
    target: String,
    message: String,
}

impl Record {
    /// Returns the timestamp exactly as written in the line.
    ///
    /// The timestamp is not validated or interpreted; it is any token without spaces.
    #[must_use]
    pub fn timestamp(&self) -> &str {
        &self.timestamp
    }

    /// Returns the record's severity.
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// Returns the target (the component that emitted the record), without the trailing `:`.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Returns the message, which may be empty.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Parses one log line of the form `<timestamp> <LEVEL> <target>: <message>`.
///
/// Fields are separated by exactly one space. The timestamp and target must be non-empty and
/// contain no spaces, the target must be followed directly by `:`, and the level must be one of
/// `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR`. The message is the rest of the line and may be
/// empty or contain spaces. A single trailing line terminator (`\n` or `\r\n`) is ignored.
///
/// # Errors
///
/// Returns a [`MalformedLineError`] describing why the line does not match the format.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:00Z WARN db.pool: pool exhausted")?;
/// assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
/// assert_eq!(record.level(), Level::Warn);
/// assert_eq!(record.target(), "db.pool");
/// assert_eq!(record.message(), "pool exhausted");
///
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE db.pool: hi").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::MalformedLineError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record, MalformedLineError> {
    let line = strip_line_terminator(line);

    let (timestamp, rest) =
        split_field(line).ok_or_else(|| MalformedLineError::new(Kind::MissingLevel))?;
    if timestamp.is_empty() {
        return Err(MalformedLineError::new(Kind::EmptyTimestamp));
    }

    let (level, rest) =
        split_field(rest).ok_or_else(|| MalformedLineError::new(Kind::MissingTarget))?;
    let level = level
        .parse::<Level>()
        .map_err(|e| MalformedLineError::new(Kind::UnknownLevel(e.input().to_owned())))?;

    let (target, message) =
        split_field(rest).ok_or_else(|| MalformedLineError::new(Kind::MissingMessageSeparator))?;
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| MalformedLineError::new(Kind::MissingTargetColon))?;
    if target.is_empty() {
        return Err(MalformedLineError::new(Kind::EmptyTarget));
    }

    Ok(Record {
        timestamp: timestamp.to_owned(),
        level,
        target: target.to_owned(),
        message: message.to_owned(),
    })
}

/// Removes one trailing `\n` or `\r\n`, if present.
fn strip_line_terminator(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// Splits off the field before the first space, returning it and everything after that space.
fn split_field(s: &str) -> Option<(&str, &str)> {
    s.split_once(' ')
}

/// The error returned by [`parse_line`] when a line does not match the log format.
///
/// Its [`Display`](fmt::Display) output is a human-readable reason, e.g.
/// `malformed log line: unknown level "NOTICE"`. Use the `is_*` methods to check for specific
/// reasons programmatically.
#[derive(Debug)]
pub struct MalformedLineError {
    kind: Kind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    /// No space after the timestamp.
    MissingLevel,
    /// The line starts with a space.
    EmptyTimestamp,
    /// The level token is not a known level.
    UnknownLevel(String),
    /// No space after the level.
    MissingTarget,
    /// No space after the target.
    MissingMessageSeparator,
    /// The token after the level does not end with `:`.
    MissingTargetColon,
    /// The target is just `:`.
    EmptyTarget,
}

impl MalformedLineError {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the level field is not one of the known levels.
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, Kind::UnknownLevel(_))
    }

    /// Returns `true` if the line ends before all fields are present (timestamp, level and
    /// target, each followed by a space).
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(
            self.kind,
            Kind::MissingLevel | Kind::MissingTarget | Kind::MissingMessageSeparator
        )
    }

    /// Returns `true` if the timestamp or target field is empty (for example because of a
    /// doubled space).
    #[must_use]
    pub fn is_empty_field(&self) -> bool {
        matches!(self.kind, Kind::EmptyTimestamp | Kind::EmptyTarget)
    }

    /// Returns `true` if the target is not followed directly by `:`.
    #[must_use]
    pub fn is_missing_target_colon(&self) -> bool {
        matches!(self.kind, Kind::MissingTargetColon)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Backtraces are only captured when enabled via `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for MalformedLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            Kind::MissingLevel => f.write_str("missing level after timestamp"),
            Kind::EmptyTimestamp => f.write_str("empty timestamp"),
            Kind::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            Kind::MissingTarget => f.write_str("missing target after level"),
            Kind::MissingMessageSeparator => f.write_str("missing \": \" after target"),
            Kind::MissingTargetColon => f.write_str("target is not followed by ':'"),
            Kind::EmptyTarget => f.write_str("empty target"),
        }
    }
}

impl std::error::Error for MalformedLineError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(line: &str) -> Kind {
        parse_line(line).unwrap_err().kind
    }

    #[test]
    fn parses_example_line() {
        let record =
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
        assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
        assert_eq!(record.level(), Level::Info);
        assert_eq!(record.target(), "http.server");
        assert_eq!(record.message(), "request served in 12ms");
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let record = parse_line(&format!("t {level} a: m")).unwrap();
            assert_eq!(record.level(), level);
        }
    }

    #[test]
    fn message_may_be_empty() {
        let record = parse_line("t ERROR a: ").unwrap();
        assert_eq!(record.message(), "");
    }

    #[test]
    fn message_keeps_inner_and_surrounding_spaces_and_colons() {
        let record = parse_line("t WARN a:  two  spaces: here ").unwrap();
        assert_eq!(record.message(), " two  spaces: here ");
    }

    #[test]
    fn target_may_contain_colons() {
        let record = parse_line("t DEBUG my_crate::module: hi").unwrap();
        assert_eq!(record.target(), "my_crate::module");
    }

    #[test]
    fn timestamp_is_any_non_space_token() {
        let record = parse_line("not-a-date TRACE a: m").unwrap();
        assert_eq!(record.timestamp(), "not-a-date");
    }

    #[test]
    fn strips_one_line_terminator() {
        assert_eq!(parse_line("t INFO a: m\n").unwrap().message(), "m");
        assert_eq!(parse_line("t INFO a: m\r\n").unwrap().message(), "m");
        assert_eq!(parse_line("t INFO a: m\n\n").unwrap().message(), "m\n");
    }

    #[test]
    fn rejects_truncated_lines() {
        assert_eq!(kind(""), Kind::MissingLevel);
        assert_eq!(kind("2026-11-21T10:00:00Z"), Kind::MissingLevel);
        assert_eq!(kind("t INFO"), Kind::MissingTarget);
        assert_eq!(kind("t INFO a:"), Kind::MissingMessageSeparator);
        assert!(parse_line("t INFO a:").unwrap_err().is_truncated());
    }

    #[test]
    fn rejects_empty_timestamp() {
        let err = parse_line(" INFO a: m").unwrap_err();
        assert_eq!(err.kind, Kind::EmptyTimestamp);
        assert!(err.is_empty_field());
    }

    #[test]
    fn rejects_unknown_or_lowercase_level() {
        assert_eq!(kind("t info a: m"), Kind::UnknownLevel("info".into()));
        assert_eq!(kind("t FATAL a: m"), Kind::UnknownLevel("FATAL".into()));
        // A doubled space makes the level field empty.
        assert_eq!(kind("t  INFO a: m"), Kind::UnknownLevel(String::new()));
        assert!(parse_line("t NOTICE a: m").unwrap_err().is_unknown_level());
    }

    #[test]
    fn rejects_target_without_colon() {
        assert_eq!(kind("t INFO a m"), Kind::MissingTargetColon);
        // Space before the colon.
        assert_eq!(kind("t INFO a : m"), Kind::MissingTargetColon);
        // Doubled space before the target.
        assert_eq!(kind("t INFO  a: m"), Kind::MissingTargetColon);
        assert!(
            parse_line("t INFO a m")
                .unwrap_err()
                .is_missing_target_colon()
        );
    }

    #[test]
    fn rejects_colon_not_followed_by_space() {
        assert_eq!(kind("t INFO a:m and more"), Kind::MissingTargetColon);
    }

    #[test]
    fn rejects_empty_target() {
        let err = parse_line("t INFO : m").unwrap_err();
        assert_eq!(err.kind, Kind::EmptyTarget);
        assert!(err.is_empty_field());
    }

    #[test]
    fn error_message_states_reason() {
        let err = parse_line("t NOTICE a: m").unwrap_err();
        assert_eq!(
            err.to_string(),
            "malformed log line: unknown level \"NOTICE\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            parse_line("t INFO a:").unwrap_err().to_string(),
            "malformed log line: missing \": \" after target"
        );
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Record>();
        assert_send_sync::<MalformedLineError>();
        assert_send_sync::<Level>();
    }
}
