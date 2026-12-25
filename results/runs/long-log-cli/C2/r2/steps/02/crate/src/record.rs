//! Parsing of individual log lines into records.

use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;

use crate::Level;

/// A single parsed log line.
///
/// A record borrows its fields from the line it was parsed from, so parsing
/// does not allocate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// Returns the timestamp token exactly as written in the line.
    ///
    /// The timestamp is not validated or interpreted; it is whatever
    /// space-free token starts the line.
    #[must_use]
    pub const fn timestamp(&self) -> &'a str {
        self.timestamp
    }

    /// Returns the severity level.
    #[must_use]
    pub const fn level(&self) -> Level {
        self.level
    }

    /// Returns the target (the component that emitted the line), without the
    /// trailing `:`.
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

/// Parses one log line into a [`Record`].
///
/// The expected format is
///
/// ```text
/// <timestamp> <LEVEL> <target>: <message>
/// ```
///
/// where the timestamp and target are non-empty and contain no spaces, the
/// level is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR` (uppercase),
/// the separators are exactly one space each, and the message is the rest of
/// the line (possibly empty, but the space after `:` is still required).
///
/// A single trailing `\n` or `\r\n` is ignored, so lines read with
/// [`BufRead::read_line`](std::io::BufRead::read_line) can be passed
/// directly. No other whitespace is trimmed.
///
/// # Errors
///
/// Returns a [`MalformedLineError`] describing the first problem found if the
/// line does not match the format.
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
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE http.server: hi").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::MalformedLineError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, MalformedLineError> {
    let line = strip_line_ending(line);
    if line.is_empty() {
        return Err(MalformedLineError::new(Kind::Empty));
    }

    let (timestamp, rest) = split_token(line);
    if timestamp.is_empty() {
        return Err(MalformedLineError::new(Kind::MissingTimestamp));
    }
    let rest = rest.ok_or_else(|| MalformedLineError::new(Kind::MissingLevel))?;

    let (level_token, rest) = split_token(rest);
    if level_token.is_empty() {
        return Err(MalformedLineError::new(Kind::MissingLevel));
    }
    let level = Level::from_token(level_token)
        .ok_or_else(|| MalformedLineError::new(Kind::UnknownLevel(level_token.to_owned())))?;
    let rest = rest.ok_or_else(|| MalformedLineError::new(Kind::MissingTarget))?;

    let (target_token, message) = split_token(rest);
    if target_token.is_empty() {
        return Err(MalformedLineError::new(Kind::MissingTarget));
    }
    let target = target_token
        .strip_suffix(':')
        .ok_or_else(|| MalformedLineError::new(Kind::MissingColon))?;
    if target.is_empty() {
        return Err(MalformedLineError::new(Kind::MissingTarget));
    }
    let message = message.ok_or_else(|| MalformedLineError::new(Kind::MissingMessageSeparator))?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

/// Splits off the text before the first space. The remainder (after that
/// space) is `None` if the input contains no space at all.
fn split_token(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((token, rest)) => (token, Some(rest)),
        None => (s, None),
    }
}

fn strip_line_ending(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// A log line that does not match the expected format.
///
/// The [`Display`](fmt::Display) output states the reason; the `is_*` methods
/// let callers distinguish reasons programmatically.
#[derive(Debug)]
pub struct MalformedLineError {
    kind: Kind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Empty,
    MissingTimestamp,
    MissingLevel,
    UnknownLevel(String),
    MissingTarget,
    MissingColon,
    MissingMessageSeparator,
}

impl MalformedLineError {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the line was empty.
    #[must_use]
    pub fn is_empty_line(&self) -> bool {
        self.kind == Kind::Empty
    }

    /// Returns `true` if the line does not start with a timestamp (it starts
    /// with a space).
    #[must_use]
    pub fn is_missing_timestamp(&self) -> bool {
        self.kind == Kind::MissingTimestamp
    }

    /// Returns `true` if no level follows the timestamp.
    #[must_use]
    pub fn is_missing_level(&self) -> bool {
        self.kind == Kind::MissingLevel
    }

    /// Returns `true` if the level token is not one of the known levels.
    ///
    /// The offending token is available via [`unknown_level`](Self::unknown_level).
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, Kind::UnknownLevel(_))
    }

    /// Returns the unrecognized level token, if that is why the line is
    /// malformed.
    #[must_use]
    pub fn unknown_level(&self) -> Option<&str> {
        match &self.kind {
            Kind::UnknownLevel(token) => Some(token),
            _ => None,
        }
    }

    /// Returns `true` if no target follows the level, or the target is empty.
    #[must_use]
    pub fn is_missing_target(&self) -> bool {
        self.kind == Kind::MissingTarget
    }

    /// Returns `true` if the target is not directly followed by `:`.
    #[must_use]
    pub fn is_missing_colon(&self) -> bool {
        self.kind == Kind::MissingColon
    }

    /// Returns `true` if the `:` after the target is not followed by the
    /// space that separates it from the message.
    #[must_use]
    pub fn is_missing_message_separator(&self) -> bool {
        self.kind == Kind::MissingMessageSeparator
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for MalformedLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            Kind::Empty => f.write_str("line is empty"),
            Kind::MissingTimestamp => f.write_str("missing timestamp"),
            Kind::MissingLevel => f.write_str("missing level after timestamp"),
            Kind::UnknownLevel(token) => write!(
                f,
                "unknown level {token:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            Kind::MissingTarget => f.write_str("missing target after level"),
            Kind::MissingColon => f.write_str("target is not followed by ':'"),
            Kind::MissingMessageSeparator => f.write_str("missing space after 'target:'"),
        }
    }
}

impl Error for MalformedLineError {}

#[cfg(test)]
mod tests {
    use super::*;

    const TS: &str = "2026-11-21T10:00:00Z";

    fn parse_ok(line: &str) -> Record<'_> {
        match parse_line(line) {
            Ok(record) => record,
            Err(err) => panic!("expected {line:?} to parse, got: {err}"),
        }
    }

    fn parse_err(line: &str) -> MalformedLineError {
        match parse_line(line) {
            Ok(record) => panic!("expected {line:?} to be malformed, got: {record:?}"),
            Err(err) => err,
        }
    }

    #[test]
    fn parses_example_line() {
        let record = parse_ok("2026-11-21T10:00:00Z INFO http.server: request served in 12ms");
        assert_eq!(record.timestamp(), TS);
        assert_eq!(record.level(), Level::Info);
        assert_eq!(record.target(), "http.server");
        assert_eq!(record.message(), "request served in 12ms");
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("{TS} {level} app: hello");
            assert_eq!(parse_ok(&line).level(), level);
        }
    }

    #[test]
    fn timestamp_is_any_space_free_token() {
        let record = parse_ok("not-a-date DEBUG app: x");
        assert_eq!(record.timestamp(), "not-a-date");
    }

    #[test]
    fn message_may_be_empty() {
        let line = format!("{TS} ERROR app: ");
        let record = parse_ok(&line);
        assert_eq!(record.message(), "");
    }

    #[test]
    fn message_keeps_inner_and_surrounding_spaces_and_colons() {
        let line = format!("{TS} WARN app:  a: b  c ");
        let record = parse_ok(&line);
        assert_eq!(record.message(), " a: b  c ");
    }

    #[test]
    fn target_may_contain_colons() {
        let line = format!("{TS} INFO my_crate::module: hi");
        let record = parse_ok(&line);
        assert_eq!(record.target(), "my_crate::module");
        assert_eq!(record.message(), "hi");
    }

    #[test]
    fn strips_single_trailing_line_ending() {
        assert_eq!(parse_ok(&format!("{TS} INFO app: hi\n")).message(), "hi");
        assert_eq!(parse_ok(&format!("{TS} INFO app: hi\r\n")).message(), "hi");
        assert_eq!(parse_ok(&format!("{TS} INFO app: \n")).message(), "");
        // Only one line ending is stripped; a lone '\r' is message content.
        assert_eq!(parse_ok(&format!("{TS} INFO app: hi\r")).message(), "hi\r");
    }

    #[test]
    fn empty_line() {
        assert!(parse_err("").is_empty_line());
        assert!(parse_err("\n").is_empty_line());
        assert!(parse_err("\r\n").is_empty_line());
    }

    #[test]
    fn missing_timestamp() {
        assert!(parse_err(" INFO app: hi").is_missing_timestamp());
    }

    #[test]
    fn missing_level() {
        assert!(parse_err(TS).is_missing_level());
        assert!(parse_err(&format!("{TS} ")).is_missing_level());
        assert!(parse_err(&format!("{TS}  INFO app: hi")).is_missing_level());
    }

    #[test]
    fn unknown_level() {
        for bad in ["info", "Warn", "WARNING", "FATAL"] {
            let err = parse_err(&format!("{TS} {bad} app: hi"));
            assert!(err.is_unknown_level(), "{bad}");
            assert_eq!(err.unknown_level(), Some(bad));
        }
        // A bad level is reported even when nothing follows it.
        assert_eq!(
            parse_err(&format!("{TS} NOTICE")).unknown_level(),
            Some("NOTICE")
        );
    }

    #[test]
    fn missing_target() {
        assert!(parse_err(&format!("{TS} INFO")).is_missing_target());
        assert!(parse_err(&format!("{TS} INFO ")).is_missing_target());
        assert!(parse_err(&format!("{TS} INFO  app: hi")).is_missing_target());
        assert!(parse_err(&format!("{TS} INFO : hi")).is_missing_target());
    }

    #[test]
    fn missing_colon() {
        assert!(parse_err(&format!("{TS} INFO app hi")).is_missing_colon());
        assert!(parse_err(&format!("{TS} INFO app")).is_missing_colon());
        assert!(parse_err(&format!("{TS} INFO app :hi")).is_missing_colon());
        assert!(parse_err(&format!("{TS} INFO app:hi")).is_missing_colon());
    }

    #[test]
    fn missing_message_separator() {
        assert!(parse_err(&format!("{TS} INFO app:")).is_missing_message_separator());
        assert!(parse_err(&format!("{TS} INFO app:\n")).is_missing_message_separator());
    }

    #[test]
    fn tab_is_not_a_separator() {
        // The tab stays inside the timestamp token, so "app:" is read as the level.
        let err = parse_err(&format!("{TS}\tINFO app: hi"));
        assert_eq!(err.unknown_level(), Some("app:"));
    }

    #[test]
    fn exactly_one_reason_is_reported() {
        let err = parse_err(&format!("{TS} INFO app hi"));
        let flags = [
            err.is_empty_line(),
            err.is_missing_timestamp(),
            err.is_missing_level(),
            err.is_unknown_level(),
            err.is_missing_target(),
            err.is_missing_colon(),
            err.is_missing_message_separator(),
        ];
        assert_eq!(flags.iter().filter(|&&f| f).count(), 1);
        assert_eq!(err.unknown_level(), None);
    }

    #[test]
    fn display_states_reason() {
        assert_eq!(
            parse_err(&format!("{TS} NOTICE app: hi")).to_string(),
            "malformed log line: unknown level \"NOTICE\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            parse_err(&format!("{TS} INFO app hi")).to_string(),
            "malformed log line: target is not followed by ':'"
        );
        assert_eq!(
            parse_err("").to_string(),
            "malformed log line: line is empty"
        );
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Record<'_>>();
        assert_send_sync::<MalformedLineError>();
    }
}
