//! Parsing of individual log lines.

use std::backtrace::Backtrace;
use std::fmt;

use crate::level::Level;

/// A single parsed log line.
///
/// A record borrows its fields from the line it was parsed from; see
/// [`parse_line`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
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
    #[must_use]
    pub fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, which may be empty.
    #[must_use]
    pub fn message(&self) -> &'a str {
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
/// where fields are separated by exactly one space, the timestamp and target
/// contain no spaces, the level is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or
/// `ERROR` (uppercase), and the message is the rest of the line, possibly
/// empty. The target may itself contain colons (e.g. `app::db`); only the
/// last character before the space must be `:`.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines
/// read with [`BufRead::read_line`](std::io::BufRead::read_line) can be
/// passed directly.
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
/// let record = parse_line("2026-11-21T10:00:00Z WARN app::db: slow query")?;
/// assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
/// assert_eq!(record.level(), Level::Warn);
/// assert_eq!(record.target(), "app::db");
/// assert_eq!(record.message(), "slow query");
///
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE app: hi").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::ParseError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = strip_line_terminator(line);
    if line.is_empty() {
        return Err(ParseError::new(ErrorKind::EmptyLine));
    }

    let (timestamp, rest) = split_field(line);
    if timestamp.is_empty() {
        return Err(ParseError::new(ErrorKind::MissingTimestamp));
    }

    let Some(rest) = rest else {
        return Err(ParseError::new(ErrorKind::MissingLevel));
    };
    let (level, rest) = split_field(rest);
    if level.is_empty() {
        return Err(ParseError::new(ErrorKind::MissingLevel));
    }
    let level: Level = level
        .parse()
        .map_err(|_| ParseError::new(ErrorKind::UnknownLevel(level.to_owned())))?;

    let Some(rest) = rest else {
        return Err(ParseError::new(ErrorKind::MissingTarget));
    };
    let (target_field, message) = split_field(rest);
    let Some(target) = target_field.strip_suffix(':') else {
        return Err(ParseError::new(if target_field.is_empty() {
            ErrorKind::MissingTarget
        } else {
            ErrorKind::MissingColon(target_field.to_owned())
        }));
    };
    if target.is_empty() {
        return Err(ParseError::new(ErrorKind::MissingTarget));
    }
    let Some(message) = message else {
        return Err(ParseError::new(ErrorKind::MissingMessageSeparator));
    };

    Ok(Record {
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

/// Splits off the text before the first space.
///
/// Returns the field and, if there was a space, everything after it.
fn split_field(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((field, rest)) => (field, Some(rest)),
        None => (s, None),
    }
}

/// The error returned when a line does not match the log format.
///
/// Use the `is_*` methods to find out what was wrong, or display the error
/// for a human-readable reason.
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    EmptyLine,
    MissingTimestamp,
    MissingLevel,
    UnknownLevel(String),
    MissingTarget,
    MissingColon(String),
    MissingMessageSeparator,
}

impl ParseError {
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

    /// Returns `true` if no level followed the timestamp.
    #[must_use]
    pub fn is_missing_level(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingLevel)
    }

    /// Returns `true` if the level was not one of the known uppercase names.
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
        matches!(self.kind, ErrorKind::MissingColon(_))
    }

    /// Returns `true` if the `:` after the target was not followed by a space.
    #[must_use]
    pub fn is_missing_message_separator(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingMessageSeparator)
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            ErrorKind::EmptyLine => f.write_str("line is empty"),
            ErrorKind::MissingTimestamp => f.write_str("line does not start with a timestamp"),
            ErrorKind::MissingLevel => f.write_str("expected a level after the timestamp"),
            ErrorKind::UnknownLevel(found) => write!(
                f,
                "unknown level {found:?}, expected one of TRACE, DEBUG, INFO, WARN, ERROR"
            ),
            ErrorKind::MissingTarget => f.write_str("expected a target after the level"),
            ErrorKind::MissingColon(found) => {
                write!(f, "target {found:?} is not followed by ':'")
            }
            ErrorKind::MissingMessageSeparator => {
                f.write_str("expected a space after the target's ':'")
            }
        }
    }
}

impl fmt::Debug for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self} ({:?})\n{}", self.kind, self.backtrace)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    const TS: &str = "2026-11-21T10:00:00Z";

    #[test]
    fn parses_example_line() {
        let record =
            parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms").unwrap();
        assert_eq!(record.timestamp(), TS);
        assert_eq!(record.level(), Level::Info);
        assert_eq!(record.target(), "http.server");
        assert_eq!(record.message(), "request served in 12ms");
    }

    #[test]
    fn parses_every_level() {
        for level in Level::ALL {
            let line = format!("{TS} {level} app: hello");
            assert_eq!(parse_line(&line).unwrap().level(), level);
        }
    }

    #[test]
    fn accepts_empty_message() {
        let line = format!("{TS} DEBUG app: ");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.message(), "");
    }

    #[test]
    fn message_keeps_extra_spaces_and_colons() {
        let line = format!("{TS} ERROR app:  a: b  ");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.message(), " a: b  ");
    }

    #[test]
    fn target_may_contain_colons() {
        let line = format!("{TS} TRACE app::db::pool: idle");
        let record = parse_line(&line).unwrap();
        assert_eq!(record.target(), "app::db::pool");
        assert_eq!(record.message(), "idle");
    }

    #[test]
    fn timestamp_is_any_token() {
        let record = parse_line("12345 WARN app: x").unwrap();
        assert_eq!(record.timestamp(), "12345");
    }

    #[test]
    fn ignores_one_trailing_line_terminator() {
        assert_eq!(
            parse_line(&format!("{TS} INFO app: hi\n"))
                .unwrap()
                .message(),
            "hi"
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app: hi\r\n"))
                .unwrap()
                .message(),
            "hi"
        );
        assert_eq!(
            parse_line(&format!("{TS} INFO app: \n")).unwrap().message(),
            ""
        );
        // Only one terminator is stripped; a lone '\r' is part of the message.
        assert_eq!(
            parse_line(&format!("{TS} INFO app: hi\r"))
                .unwrap()
                .message(),
            "hi\r"
        );
    }

    #[test]
    fn rejects_empty_line() {
        assert!(parse_line("").unwrap_err().is_empty_line());
        assert!(parse_line("\n").unwrap_err().is_empty_line());
    }

    #[test]
    fn rejects_missing_timestamp() {
        assert!(
            parse_line(" INFO app: hi")
                .unwrap_err()
                .is_missing_timestamp()
        );
    }

    #[test]
    fn rejects_missing_level() {
        assert!(parse_line(TS).unwrap_err().is_missing_level());
        assert!(
            parse_line(&format!("{TS} "))
                .unwrap_err()
                .is_missing_level()
        );
        assert!(
            parse_line(&format!("{TS}  INFO app: hi"))
                .unwrap_err()
                .is_missing_level()
        );
    }

    #[test]
    fn rejects_unknown_level() {
        for bad in ["info", "Info", "WARNING", "FATAL"] {
            let err = parse_line(&format!("{TS} {bad} app: hi")).unwrap_err();
            assert!(err.is_unknown_level(), "{bad}");
            assert!(err.to_string().contains(bad), "{err}");
        }
    }

    #[test]
    fn rejects_missing_target() {
        assert!(
            parse_line(&format!("{TS} INFO"))
                .unwrap_err()
                .is_missing_target()
        );
        assert!(
            parse_line(&format!("{TS} INFO "))
                .unwrap_err()
                .is_missing_target()
        );
        assert!(
            parse_line(&format!("{TS} INFO : hi"))
                .unwrap_err()
                .is_missing_target()
        );
        assert!(
            parse_line(&format!("{TS} INFO  app: hi"))
                .unwrap_err()
                .is_missing_target()
        );
    }

    #[test]
    fn rejects_missing_colon() {
        assert!(
            parse_line(&format!("{TS} INFO app hi"))
                .unwrap_err()
                .is_missing_colon()
        );
        assert!(
            parse_line(&format!("{TS} INFO app"))
                .unwrap_err()
                .is_missing_colon()
        );
        assert!(
            parse_line(&format!("{TS} INFO app : hi"))
                .unwrap_err()
                .is_missing_colon()
        );
    }

    #[test]
    fn rejects_missing_message_separator() {
        let err = parse_line(&format!("{TS} INFO app:")).unwrap_err();
        assert!(err.is_missing_message_separator());
        // A colon inside the target token is not the separator.
        let err = parse_line(&format!("{TS} INFO app:hi")).unwrap_err();
        assert!(err.is_missing_colon());
    }

    #[test]
    fn error_display_gives_reason() {
        let err = parse_line(&format!("{TS} INFO app hi")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "malformed log line: target \"app\" is not followed by ':'"
        );
    }

    #[test]
    fn exactly_one_predicate_holds() {
        let lines = [
            String::new(),
            " INFO app: hi".to_owned(),
            TS.to_owned(),
            format!("{TS} NOPE app: hi"),
            format!("{TS} INFO"),
            format!("{TS} INFO app hi"),
            format!("{TS} INFO app:"),
        ];
        for line in &lines {
            let err = parse_line(line).unwrap_err();
            let hits = [
                err.is_empty_line(),
                err.is_missing_timestamp(),
                err.is_missing_level(),
                err.is_unknown_level(),
                err.is_missing_target(),
                err.is_missing_colon(),
                err.is_missing_message_separator(),
            ]
            .into_iter()
            .filter(|&b| b)
            .count();
            assert_eq!(hits, 1, "{line:?}");
        }
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<ParseError>();
    }
}
