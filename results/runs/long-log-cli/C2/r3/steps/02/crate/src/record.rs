//! Parsing of individual log lines into records.

use std::error::Error;
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// A single parsed log line.
///
/// The record borrows its fields from the line it was parsed from, so
/// a successful parse never allocates. Copy a field (e.g. `record.target().to_owned()`)
/// if it must outlive the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogRecord<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> LogRecord<'a> {
    /// Returns the timestamp token exactly as written in the line.
    ///
    /// The timestamp is not validated beyond being non-empty and free of
    /// spaces.
    #[must_use]
    pub const fn timestamp(&self) -> &'a str {
        self.timestamp
    }

    /// Returns the record's severity level.
    #[must_use]
    pub const fn level(&self) -> Level {
        self.level
    }

    /// Returns the target, without the trailing `:`.
    #[must_use]
    pub const fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, which may be empty.
    #[must_use]
    pub const fn message(&self) -> &'a str {
        self.message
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
/// where fields are separated by exactly one space, the timestamp and
/// target are non-empty and contain no spaces, the level is one of `TRACE`,
/// `DEBUG`, `INFO`, `WARN` or `ERROR`, and the message is the rest of the
/// line. The message may be empty; in that case the space after the
/// target's `:` may be omitted, so both `"... app: "` and `"... app:"`
/// parse with an empty message.
///
/// `line` should not include a line terminator; any trailing `\n` or `\r`
/// becomes part of the message. Iterating with [`str::lines`] or
/// [`BufRead::lines`](std::io::BufRead::lines) strips terminators already.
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
/// let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
/// assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
/// assert_eq!(record.level(), Level::Info);
/// assert_eq!(record.target(), "http.server");
/// assert_eq!(record.message(), "request served in 12ms");
///
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE app: hi").unwrap_err();
/// assert!(err.is_invalid_level());
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
pub fn parse_line(line: &str) -> Result<LogRecord<'_>, ParseLineError> {
    let (timestamp, rest) = line
        .split_once(' ')
        .ok_or_else(|| ParseLineError::new(ErrorKind::MissingLevel))?;
    if timestamp.is_empty() {
        return Err(ParseLineError::new(ErrorKind::EmptyTimestamp));
    }

    let (level, rest) = match rest.split_once(' ') {
        Some((level, rest)) => (level, Some(rest)),
        None => (rest, None),
    };
    let level = level
        .parse::<Level>()
        .map_err(|e| ParseLineError::new(ErrorKind::InvalidLevel(e)))?;
    let rest = rest.ok_or_else(|| ParseLineError::new(ErrorKind::MissingTarget))?;

    let (target, message) = rest.split_once(' ').unwrap_or((rest, ""));
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| ParseLineError::new(ErrorKind::MissingColon))?;
    if target.is_empty() {
        return Err(ParseLineError::new(ErrorKind::EmptyTarget));
    }

    Ok(LogRecord {
        timestamp,
        level,
        target,
        message,
    })
}

/// The error returned by [`parse_line`] when a line is malformed.
///
/// Its [`Display`](fmt::Display) output states the reason, e.g.
/// `malformed log line: unknown level "NOTICE", expected one of ...`.
/// The `is_*` methods allow checking the reason programmatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLineError {
    kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    EmptyTimestamp,
    MissingLevel,
    InvalidLevel(ParseLevelError),
    MissingTarget,
    MissingColon,
    EmptyTarget,
}

impl ParseLineError {
    const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }

    /// Returns `true` if the line is empty or starts with a space, so no
    /// timestamp could be read.
    #[must_use]
    pub const fn is_empty_timestamp(&self) -> bool {
        matches!(self.kind, ErrorKind::EmptyTimestamp)
    }

    /// Returns `true` if the line ends after the timestamp.
    #[must_use]
    pub const fn is_missing_level(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingLevel)
    }

    /// Returns `true` if the level field is not a known level name.
    ///
    /// This includes an empty level, as caused by two spaces after the
    /// timestamp. The underlying [`ParseLevelError`] is available through
    /// [`Error::source`].
    #[must_use]
    pub const fn is_invalid_level(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidLevel(_))
    }

    /// Returns `true` if the line ends after the level.
    #[must_use]
    pub const fn is_missing_target(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTarget)
    }

    /// Returns `true` if the target is not directly followed by `:`.
    #[must_use]
    pub const fn is_missing_colon(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingColon)
    }

    /// Returns `true` if the target before the `:` is empty.
    #[must_use]
    pub const fn is_empty_target(&self) -> bool {
        matches!(self.kind, ErrorKind::EmptyTarget)
    }
}

impl fmt::Display for ParseLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            ErrorKind::EmptyTimestamp => f.write_str("missing timestamp at start of line"),
            ErrorKind::MissingLevel => f.write_str("missing level after timestamp"),
            ErrorKind::InvalidLevel(e) => fmt::Display::fmt(e, f),
            ErrorKind::MissingTarget => f.write_str("missing target after level"),
            ErrorKind::MissingColon => f.write_str("target is not followed by ':'"),
            ErrorKind::EmptyTarget => f.write_str("empty target before ':'"),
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

    fn ok(line: &str) -> LogRecord<'_> {
        parse_line(line).unwrap_or_else(|e| panic!("{line:?} should parse: {e}"))
    }

    fn err(line: &str) -> ParseLineError {
        match parse_line(line) {
            Ok(record) => panic!("{line:?} should be malformed, got {record:?}"),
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
            let line = format!("{TS} {level} app: hello");
            assert_eq!(ok(&line).level(), level);
        }
    }

    #[test]
    fn timestamp_is_any_token() {
        assert_eq!(ok("whenever INFO app: x").timestamp(), "whenever");
    }

    #[test]
    fn message_is_rest_of_line_verbatim() {
        let line = format!("{TS} ERROR app: a:  b  c: d ");
        let record = ok(&line);
        assert_eq!(record.message(), "a:  b  c: d ");
    }

    #[test]
    fn message_may_be_empty() {
        assert_eq!(ok(&format!("{TS} INFO app: ")).message(), "");
        assert_eq!(ok(&format!("{TS} INFO app:")).message(), "");
    }

    #[test]
    fn target_may_contain_colons() {
        let line = format!("{TS} DEBUG crate::module: msg");
        let record = ok(&line);
        assert_eq!(record.target(), "crate::module");
        assert_eq!(record.message(), "msg");
    }

    #[test]
    fn trailing_carriage_return_stays_in_message() {
        assert_eq!(ok(&format!("{TS} INFO app: hi\r")).message(), "hi\r");
    }

    #[test]
    fn rejects_empty_line() {
        assert!(err("").is_missing_level());
    }

    #[test]
    fn rejects_leading_space() {
        assert!(err(&format!(" {TS} INFO app: x")).is_empty_timestamp());
    }

    #[test]
    fn rejects_timestamp_only() {
        assert!(err(TS).is_missing_level());
    }

    #[test]
    fn rejects_unknown_or_lowercase_level() {
        for level in ["NOTICE", "info", "Warn", "WARNING"] {
            let e = err(&format!("{TS} {level} app: x"));
            assert!(e.is_invalid_level(), "{level}");
            let source = e.source().expect("invalid level has a source");
            assert!(source.to_string().contains(level));
        }
    }

    #[test]
    fn rejects_double_space_between_fields() {
        assert!(err(&format!("{TS}  INFO app: x")).is_invalid_level());
        assert!(err(&format!("{TS} INFO  app: x")).is_missing_colon());
    }

    #[test]
    fn rejects_missing_target() {
        assert!(err(&format!("{TS} INFO")).is_missing_target());
        assert!(err(&format!("{TS} INFO ")).is_missing_colon());
    }

    #[test]
    fn rejects_target_without_colon() {
        assert!(err(&format!("{TS} INFO app message")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app :x")).is_missing_colon());
        assert!(err(&format!("{TS} INFO app:x")).is_missing_colon());
    }

    #[test]
    fn rejects_empty_target() {
        assert!(err(&format!("{TS} INFO : x")).is_empty_target());
    }

    #[test]
    fn error_display_states_reason() {
        assert_eq!(
            err(&format!("{TS} INFO app")).to_string(),
            "malformed log line: target is not followed by ':'"
        );
        assert_eq!(
            err(&format!("{TS} FATAL app: x")).to_string(),
            "malformed log line: unknown level \"FATAL\", \
             expected one of TRACE, DEBUG, INFO, WARN, ERROR"
        );
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_traits<T: Error + Send + Sync + 'static>() {}
        assert_traits::<ParseLineError>();
    }
}
