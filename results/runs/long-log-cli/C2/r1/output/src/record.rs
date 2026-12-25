//! Log records and the line parser.

use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// One parsed log line.
///
/// Created by [`parse_line`]. Its [`Display`](fmt::Display) output is the
/// line in canonical form, so displaying a parsed record reproduces the
/// original line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LogRecord {
    timestamp: String,
    level: Level,
    target: String,
    message: String,
}

impl LogRecord {
    /// Returns the timestamp exactly as written in the line.
    ///
    /// The timestamp is not validated beyond being a non-empty token without spaces.
    #[must_use]
    pub fn timestamp(&self) -> &str {
        &self.timestamp
    }

    /// Returns the severity level.
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// Returns the target, without the trailing `:`.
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

impl fmt::Display for LogRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {}: {}",
            self.timestamp, self.level, self.target, self.message
        )
    }
}

/// Parses one log line into a [`LogRecord`].
///
/// The expected format is
///
/// ```text
/// <timestamp> <LEVEL> <target>: <message>
/// ```
///
/// where the timestamp and target are non-empty and contain no spaces, the
/// level is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR`, fields are
/// separated by exactly one space, and the message is the rest of the line
/// (possibly empty). A single trailing `\n` or `\r\n` is ignored.
///
/// # Errors
///
/// Returns a [`ParseLineError`] describing why the line is malformed if it
/// does not match the format above.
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
/// assert!(err.is_invalid_level());
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
pub fn parse_line(line: &str) -> Result<LogRecord, ParseLineError> {
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(ParseLineError::new(ErrorKind::EmptyLine));
    }

    let (timestamp, rest) = line
        .split_once(' ')
        .ok_or_else(|| ParseLineError::new(ErrorKind::MissingLevel))?;
    if timestamp.is_empty() {
        return Err(ParseLineError::new(ErrorKind::MissingTimestamp));
    }

    let (level, rest) = rest
        .split_once(' ')
        .ok_or_else(|| ParseLineError::new(ErrorKind::MissingTarget))?;
    let level = level
        .parse::<Level>()
        .map_err(|e| ParseLineError::new(ErrorKind::InvalidLevel(e)))?;

    let (target, message) = match rest.split_once(' ') {
        Some((target, message)) => (target, Some(message)),
        None => (rest, None),
    };
    if target.is_empty() {
        return Err(ParseLineError::new(ErrorKind::MissingTarget));
    }
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| ParseLineError::new(ErrorKind::MissingColon))?;
    if target.is_empty() {
        return Err(ParseLineError::new(ErrorKind::EmptyTarget));
    }
    let message = message.ok_or_else(|| ParseLineError::new(ErrorKind::MissingMessageSeparator))?;

    Ok(LogRecord {
        timestamp: timestamp.to_owned(),
        level,
        target: target.to_owned(),
        message: message.to_owned(),
    })
}

fn strip_line_terminator(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// The error returned by [`parse_line`] when a line is malformed.
///
/// Its [`Display`](fmt::Display) output states the reason. Use the `is_*`
/// methods to inspect the reason programmatically.
#[derive(Debug)]
pub struct ParseLineError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    EmptyLine,
    MissingTimestamp,
    MissingLevel,
    InvalidLevel(ParseLevelError),
    MissingTarget,
    MissingColon,
    EmptyTarget,
    MissingMessageSeparator,
}

impl ParseLineError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the line was empty.
    #[must_use]
    pub fn is_empty_line(&self) -> bool {
        matches!(self.kind, ErrorKind::EmptyLine)
    }

    /// Returns `true` if the line started with a space instead of a timestamp.
    #[must_use]
    pub fn is_missing_timestamp(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTimestamp)
    }

    /// Returns `true` if the line ended after the timestamp.
    #[must_use]
    pub fn is_missing_level(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingLevel)
    }

    /// Returns `true` if the level was not one of the known level names.
    #[must_use]
    pub fn is_invalid_level(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidLevel(_))
    }

    /// Returns `true` if there was no target after the level.
    #[must_use]
    pub fn is_missing_target(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTarget)
    }

    /// Returns `true` if the target was not directly followed by `:`.
    #[must_use]
    pub fn is_missing_colon(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingColon)
    }

    /// Returns `true` if the target was empty, i.e. the `:` came directly after the level.
    #[must_use]
    pub fn is_empty_target(&self) -> bool {
        matches!(self.kind, ErrorKind::EmptyTarget)
    }

    /// Returns `true` if the `:` after the target was not followed by a space.
    #[must_use]
    pub fn is_missing_message_separator(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingMessageSeparator)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            ErrorKind::EmptyLine => f.write_str("line is empty"),
            ErrorKind::MissingTimestamp => f.write_str("missing timestamp"),
            ErrorKind::MissingLevel => f.write_str("missing level after timestamp"),
            ErrorKind::InvalidLevel(e) => fmt::Display::fmt(e, f),
            ErrorKind::MissingTarget => f.write_str("missing target after level"),
            ErrorKind::MissingColon => f.write_str("target is not followed by ':'"),
            ErrorKind::EmptyTarget => f.write_str("target is empty"),
            ErrorKind::MissingMessageSeparator => f.write_str("missing space after 'target:'"),
        }
    }
}

impl Error for ParseLineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            ErrorKind::InvalidLevel(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TS: &str = "2026-11-21T10:00:00Z";

    fn ok(line: &str) -> LogRecord {
        parse_line(line).unwrap_or_else(|e| panic!("{line:?} should parse, got: {e}"))
    }

    fn err(line: &str) -> ParseLineError {
        match parse_line(line) {
            Ok(record) => panic!("{line:?} should be malformed, got: {record:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn parses_example_line() {
        let record = ok("2026-11-21T10:00:00Z INFO http.server: request served in 12ms");
        assert_eq!(record.timestamp(), TS);
        assert_eq!(record.level(), Level::Info);
        assert_eq!(record.target(), "http.server");
        assert_eq!(record.message(), "request served in 12ms");
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let record = ok(&format!("{TS} {level} app: hi"));
            assert_eq!(record.level(), level);
        }
    }

    #[test]
    fn message_may_be_empty() {
        let record = ok(&format!("{TS} ERROR app: "));
        assert_eq!(record.message(), "");
    }

    #[test]
    fn message_is_kept_verbatim() {
        let record = ok(&format!("{TS} DEBUG app:  two  spaces: and colons:  "));
        assert_eq!(record.message(), " two  spaces: and colons:  ");
    }

    #[test]
    fn timestamp_is_any_token() {
        assert_eq!(ok("12345 INFO app: x").timestamp(), "12345");
    }

    #[test]
    fn target_may_contain_colons() {
        assert_eq!(
            ok(&format!("{TS} INFO my_crate::db: x")).target(),
            "my_crate::db"
        );
    }

    #[test]
    fn trailing_line_terminator_is_ignored() {
        assert_eq!(ok(&format!("{TS} INFO app: hi\n")).message(), "hi");
        assert_eq!(ok(&format!("{TS} INFO app: hi\r\n")).message(), "hi");
        assert_eq!(ok(&format!("{TS} INFO app: \n")).message(), "");
    }

    #[test]
    fn display_reproduces_line() {
        for line in [
            "2026-11-21T10:00:00Z INFO http.server: request served in 12ms",
            "2026-11-21T10:00:00Z TRACE a: ",
        ] {
            assert_eq!(ok(line).to_string(), line);
        }
    }

    #[test]
    fn rejects_empty_line() {
        assert!(err("").is_empty_line());
        assert!(err("\n").is_empty_line());
        assert!(err("\r\n").is_empty_line());
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert!(err(" INFO app: hi").is_missing_timestamp());
    }

    #[test]
    fn rejects_missing_level() {
        assert!(err(TS).is_missing_level());
        assert!(err("just-some-text").is_missing_level());
    }

    #[test]
    fn rejects_invalid_level() {
        for level in ["info", "Info", "WARNING", "FATAL", ""] {
            let e = err(&format!("{TS} {level} app: hi"));
            assert!(e.is_invalid_level(), "{level:?}: {e}");
            assert!(e.source().is_some());
        }
    }

    #[test]
    fn rejects_missing_target() {
        assert!(err(&format!("{TS} INFO")).is_missing_target());
        assert!(err(&format!("{TS} INFO ")).is_missing_target());
        assert!(err(&format!("{TS} INFO  app: hi")).is_missing_target());
    }

    #[test]
    fn rejects_target_without_colon() {
        assert!(err(&format!("{TS} INFO app hi")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app :hi")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app:hi")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app")).is_missing_colon());
    }

    #[test]
    fn rejects_empty_target() {
        assert!(err(&format!("{TS} INFO : hi")).is_empty_target());
    }

    #[test]
    fn rejects_missing_space_after_colon() {
        assert!(err(&format!("{TS} INFO app:")).is_missing_message_separator());
    }

    #[test]
    fn rejects_double_space_between_fields() {
        // Double space after the timestamp makes the level empty.
        assert!(err(&format!("{TS}  INFO app: hi")).is_invalid_level());
    }

    #[test]
    fn error_messages_state_the_reason() {
        let cases = [
            ("", "malformed log line: line is empty"),
            (" INFO app: x", "malformed log line: missing timestamp"),
            (TS, "malformed log line: missing level after timestamp"),
            (
                "t NOTICE app: x",
                r#"malformed log line: unknown level "NOTICE", expected one of TRACE, DEBUG, INFO, WARN or ERROR"#,
            ),
            ("t INFO", "malformed log line: missing target after level"),
            (
                "t INFO app x",
                "malformed log line: target is not followed by ':'",
            ),
            ("t INFO : x", "malformed log line: target is empty"),
            (
                "t INFO app:",
                "malformed log line: missing space after 'target:'",
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(err(line).to_string(), expected, "line {line:?}");
        }
    }

    #[test]
    fn public_types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<LogRecord>();
        assert_send_sync::<ParseLineError>();
        assert_send_sync::<ParseLevelError>();
        assert_send_sync::<Level>();
    }
}
