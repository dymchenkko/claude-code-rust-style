//! Parsing of individual log lines into records.

use std::backtrace::Backtrace;
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// A single parsed log line.
///
/// The record borrows its fields from the line it was parsed from, so parsing
/// does not allocate.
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
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogRecord<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> LogRecord<'a> {
    /// Returns the timestamp exactly as written in the line.
    ///
    /// The timestamp is not validated beyond being a non-empty token without
    /// spaces.
    #[must_use]
    pub fn timestamp(&self) -> &'a str {
        self.timestamp
    }

    /// Returns the severity level.
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// Returns the target, without the trailing `:`.
    ///
    /// The target is never empty and never contains spaces. It may contain
    /// colons, as in Rust module paths like `my_app::db`.
    #[must_use]
    pub fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, which is the rest of the line and may be empty.
    #[must_use]
    pub fn message(&self) -> &'a str {
        self.message
    }
}

impl fmt::Display for LogRecord<'_> {
    /// Formats the record back into the log line format.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {}: {}",
            self.timestamp, self.level, self.target, self.message
        )
    }
}

/// Parses a single log line into a [`LogRecord`].
///
/// The expected format is
///
/// ```text
/// <timestamp> <LEVEL> <target>: <message>
/// ```
///
/// where fields are separated by exactly one space, the timestamp and target
/// are non-empty and contain no spaces, the level is one of `TRACE`, `DEBUG`,
/// `INFO`, `WARN` or `ERROR` (uppercase), and the message is the rest of the
/// line, possibly empty. The space after the target's `:` is required even
/// when the message is empty.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines can
/// be passed with or without one.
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
/// let record = parse_line("2026-11-21T10:00:00Z WARN my_app::db: slow query\n")?;
/// assert_eq!(record.level(), Level::Warn);
/// assert_eq!(record.target(), "my_app::db");
/// assert_eq!(record.message(), "slow query");
///
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE http: hello").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
pub fn parse_line(line: &str) -> Result<LogRecord<'_>, ParseLineError> {
    try_parse(line).map_err(ParseLineError::new)
}

/// Why a line is malformed, without the cost of building a [`ParseLineError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Malformed<'a> {
    EmptyLine,
    EmptyTimestamp,
    MissingLevel,
    UnknownLevel(&'a str),
    MissingTarget,
    MissingColon,
    EmptyTarget,
    MissingMessageSeparator,
}

/// Parses a line like [`parse_line`], but reports failures cheaply.
///
/// Callers that only need to know whether a line is malformed (such as
/// [`Summary`](crate::Summary)) use this to avoid capturing a backtrace and
/// allocating for every bad line.
pub(crate) fn try_parse(line: &str) -> Result<LogRecord<'_>, Malformed<'_>> {
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(Malformed::EmptyLine);
    }

    let (timestamp, rest) = line.split_once(' ').ok_or(Malformed::MissingLevel)?;
    if timestamp.is_empty() {
        return Err(Malformed::EmptyTimestamp);
    }

    let (level, rest) = split_token(rest);
    if level.is_empty() {
        return Err(Malformed::MissingLevel);
    }
    let level = Level::from_name(level).ok_or(Malformed::UnknownLevel(level))?;

    let (target, message) = split_token(rest.ok_or(Malformed::MissingTarget)?);
    if target.is_empty() {
        return Err(Malformed::MissingTarget);
    }
    let target = target.strip_suffix(':').ok_or(Malformed::MissingColon)?;
    if target.is_empty() {
        return Err(Malformed::EmptyTarget);
    }
    let message = message.ok_or(Malformed::MissingMessageSeparator)?;

    Ok(LogRecord {
        timestamp,
        level,
        target,
        message,
    })
}

/// Removes one trailing `\n` or `\r\n`, if present.
fn strip_line_terminator(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// Splits off the next space-delimited token.
///
/// Returns the token and, if a space followed it, the remainder after that
/// space.
fn split_token(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((token, rest)) => (token, Some(rest)),
        None => (s, None),
    }
}

/// The error returned by [`parse_line`] when a line is malformed.
///
/// The [`Display`](fmt::Display) implementation describes the reason in
/// human-readable form; the `is_*` methods allow programmatic inspection.
#[derive(Debug)]
pub struct ParseLineError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    EmptyLine,
    EmptyTimestamp,
    MissingLevel,
    UnknownLevel(ParseLevelError),
    MissingTarget,
    MissingColon,
    EmptyTarget,
    MissingMessageSeparator,
}

impl ParseLineError {
    fn new(malformed: Malformed<'_>) -> Self {
        let kind = match malformed {
            Malformed::EmptyLine => ErrorKind::EmptyLine,
            Malformed::EmptyTimestamp => ErrorKind::EmptyTimestamp,
            Malformed::MissingLevel => ErrorKind::MissingLevel,
            Malformed::UnknownLevel(name) => ErrorKind::UnknownLevel(ParseLevelError::new(name)),
            Malformed::MissingTarget => ErrorKind::MissingTarget,
            Malformed::MissingColon => ErrorKind::MissingColon,
            Malformed::EmptyTarget => ErrorKind::EmptyTarget,
            Malformed::MissingMessageSeparator => ErrorKind::MissingMessageSeparator,
        };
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

    /// Returns `true` if the line started with a space, leaving the
    /// timestamp empty.
    #[must_use]
    pub fn is_empty_timestamp(&self) -> bool {
        matches!(self.kind, ErrorKind::EmptyTimestamp)
    }

    /// Returns `true` if no level followed the timestamp.
    #[must_use]
    pub fn is_missing_level(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingLevel)
    }

    /// Returns `true` if the level was not one of `TRACE`, `DEBUG`, `INFO`,
    /// `WARN` or `ERROR`.
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownLevel(_))
    }

    /// Returns `true` if no target followed the level.
    #[must_use]
    pub fn is_missing_target(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTarget)
    }

    /// Returns `true` if the target was not directly followed by `:`.
    #[must_use]
    pub fn is_missing_colon(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingColon)
    }

    /// Returns `true` if the target was empty (a bare `:`).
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
    /// The backtrace is only populated when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            ErrorKind::EmptyLine => f.write_str("line is empty"),
            ErrorKind::EmptyTimestamp => f.write_str("timestamp is empty"),
            ErrorKind::MissingLevel => f.write_str("missing level after timestamp"),
            ErrorKind::UnknownLevel(e) => fmt::Display::fmt(e, f),
            ErrorKind::MissingTarget => f.write_str("missing target after level"),
            ErrorKind::MissingColon => f.write_str("target is not followed by ':'"),
            ErrorKind::EmptyTarget => f.write_str("target is empty"),
            ErrorKind::MissingMessageSeparator => {
                f.write_str("missing space between target ':' and message")
            }
        }
    }
}

impl std::error::Error for ParseLineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::UnknownLevel(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    fn parse_ok(line: &str) -> LogRecord<'_> {
        parse_line(line).unwrap_or_else(|e| panic!("{line:?} should parse: {e}"))
    }

    fn parse_err(line: &str) -> ParseLineError {
        match parse_line(line) {
            Ok(record) => panic!("{line:?} should be malformed, got {record:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn parses_example_line() {
        let r = parse_ok("2026-11-21T10:00:00Z INFO http.server: request served in 12ms");
        assert_eq!(r.timestamp(), "2026-11-21T10:00:00Z");
        assert_eq!(r.level(), Level::Info);
        assert_eq!(r.target(), "http.server");
        assert_eq!(r.message(), "request served in 12ms");
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("ts {level} t: m");
            assert_eq!(parse_ok(&line).level(), level);
        }
    }

    #[test]
    fn empty_message_is_allowed() {
        let r = parse_ok("ts ERROR db: ");
        assert_eq!(r.target(), "db");
        assert_eq!(r.message(), "");
    }

    #[test]
    fn message_keeps_everything_after_separator() {
        let r = parse_ok("ts WARN t:  leading space, inner: colon, trailing space ");
        assert_eq!(r.message(), " leading space, inner: colon, trailing space ");
    }

    #[test]
    fn target_may_contain_colons() {
        let r = parse_ok("ts DEBUG my_app::db::pool: acquired");
        assert_eq!(r.target(), "my_app::db::pool");
        assert_eq!(r.message(), "acquired");
    }

    #[test]
    fn timestamp_is_any_token() {
        assert_eq!(parse_ok("not-a-date TRACE t: m").timestamp(), "not-a-date");
    }

    #[test]
    fn strips_one_line_terminator() {
        assert_eq!(parse_ok("ts INFO t: m\n").message(), "m");
        assert_eq!(parse_ok("ts INFO t: m\r\n").message(), "m");
        assert_eq!(parse_ok("ts INFO t: \n").message(), "");
    }

    #[test]
    fn display_round_trips() {
        let line = "2026-11-21T10:00:00Z WARN a::b: x: y ";
        assert_eq!(parse_ok(line).to_string(), line);
    }

    #[test]
    fn rejects_empty_line() {
        assert!(parse_err("").is_empty_line());
        assert!(parse_err("\n").is_empty_line());
        assert!(parse_err("\r\n").is_empty_line());
    }

    #[test]
    fn rejects_empty_timestamp() {
        assert!(parse_err(" INFO t: m").is_empty_timestamp());
    }

    #[test]
    fn rejects_missing_level() {
        assert!(parse_err("2026-11-21T10:00:00Z").is_missing_level());
        assert!(parse_err("ts ").is_missing_level());
        assert!(parse_err("ts  INFO t: m").is_missing_level());
    }

    #[test]
    fn rejects_unknown_level() {
        for line in [
            "ts info t: m",
            "ts Warn t: m",
            "ts FATAL t: m",
            "ts WARNING t: m",
        ] {
            assert!(parse_err(line).is_unknown_level(), "{line:?}");
        }
    }

    #[test]
    fn unknown_level_exposes_source() {
        let err = parse_err("ts FATAL t: m");
        let source = err.source().expect("unknown level should have a source");
        let source = source
            .downcast_ref::<ParseLevelError>()
            .expect("source should be a ParseLevelError");
        assert_eq!(source.input(), "FATAL");
    }

    #[test]
    fn rejects_missing_target() {
        assert!(parse_err("ts INFO").is_missing_target());
        assert!(parse_err("ts INFO ").is_missing_target());
        assert!(parse_err("ts INFO  t: m").is_missing_target());
    }

    #[test]
    fn rejects_target_without_colon() {
        assert!(parse_err("ts INFO http.server request served").is_missing_colon());
        assert!(parse_err("ts INFO http.server : m").is_missing_colon());
        assert!(parse_err("ts INFO http.server").is_missing_colon());
    }

    #[test]
    fn rejects_empty_target() {
        assert!(parse_err("ts INFO : m").is_empty_target());
    }

    #[test]
    fn rejects_missing_message_separator() {
        assert!(parse_err("ts INFO t:").is_missing_message_separator());
        assert!(parse_err("ts INFO t:\n").is_missing_message_separator());
    }

    #[test]
    fn error_messages_state_the_reason() {
        let cases = [
            ("", "malformed log line: line is empty"),
            (" INFO t: m", "malformed log line: timestamp is empty"),
            ("ts", "malformed log line: missing level after timestamp"),
            (
                "ts info t: m",
                r#"malformed log line: unknown level "info" (expected TRACE, DEBUG, INFO, WARN or ERROR)"#,
            ),
            ("ts INFO", "malformed log line: missing target after level"),
            (
                "ts INFO t m",
                "malformed log line: target is not followed by ':'",
            ),
            ("ts INFO : m", "malformed log line: target is empty"),
            (
                "ts INFO t:",
                "malformed log line: missing space between target ':' and message",
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_err(line).to_string(), expected, "{line:?}");
        }
    }

    #[test]
    fn types_are_thread_safe() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<LogRecord<'_>>();
        assert_send_sync::<ParseLineError>();
    }
}
