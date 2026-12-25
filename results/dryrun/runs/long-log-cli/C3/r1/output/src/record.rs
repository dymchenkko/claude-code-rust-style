use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;

use crate::level::{Level, ParseLevelError};

/// One parsed log line, borrowing its text from the input line.
///
/// Produced by [`parse_line`]. Every field is guaranteed to follow the line
/// format: the timestamp and target are non-empty and contain no spaces, and
/// the message is everything after the target's `": "` (possibly empty).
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
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// Returns the timestamp token exactly as written; it is not validated as a date.
    #[must_use]
    pub fn timestamp(&self) -> &'a str {
        self.timestamp
    }

    /// Returns the severity level.
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// Returns the target, without its trailing `:`.
    ///
    /// The target may itself contain colons, e.g. a Rust module path such as
    /// `my_app::db`.
    #[must_use]
    pub fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, which may be empty or contain any characters.
    #[must_use]
    pub fn message(&self) -> &'a str {
        self.message
    }
}

/// Parses a single log line into a [`Record`].
///
/// The expected format is
///
/// ```text
/// <timestamp> <LEVEL> <target>: <message>
/// ```
///
/// with exactly one space between the parts. The timestamp is any non-empty
/// token without spaces, the level is one of `TRACE`, `DEBUG`, `INFO`, `WARN`
/// or `ERROR` (uppercase), the target is a non-empty token without spaces
/// directly followed by `:`, and the message is the rest of the line, possibly
/// empty. The space after the `:` is required even when the message is empty.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines
/// from both [`BufRead::lines`](std::io::BufRead::lines) and
/// [`BufRead::read_line`](std::io::BufRead::read_line) can be passed directly.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:01Z ERROR my_app::db: connection lost")?;
/// assert_eq!(record.level(), Level::Error);
/// assert_eq!(record.target(), "my_app::db");
///
/// let err = parse_line("2026-11-21T10:00:02Z NOTICE db: hello").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] describing why the line is malformed if
///
/// - the timestamp is missing (the line is empty or starts with a space),
/// - the level is missing or is not one of the five known level names,
/// - the target is missing, empty, or not directly followed by `:`,
/// - there is no space between the target's `:` and the message.
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = strip_line_terminator(line);
    let mut parts = line.splitn(3, ' ');

    let timestamp = parts.next().unwrap_or_default();
    if timestamp.is_empty() {
        return Err(ParseError::new(ErrorKind::MissingTimestamp));
    }

    let level = match parts.next() {
        None | Some("") => return Err(ParseError::new(ErrorKind::MissingLevel)),
        Some(token) => token.parse::<Level>()?,
    };

    let rest = parts.next().unwrap_or_default();
    let (target_token, message) = match rest.split_once(' ') {
        Some((target_token, message)) => (target_token, Some(message)),
        None => (rest, None),
    };
    if target_token.is_empty() {
        return Err(ParseError::new(ErrorKind::MissingTarget));
    }
    let Some(target) = target_token.strip_suffix(':') else {
        return Err(ParseError::new(ErrorKind::UnterminatedTarget(
            target_token.to_owned(),
        )));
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

fn strip_line_terminator(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

/// Error returned by [`parse_line`] when a line does not match the log format.
///
/// Its [`Display`](fmt::Display) output states the reason, e.g.
/// `target "http.server" is not followed by ':'`. The `is_*` methods let
/// callers distinguish reasons programmatically.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    MissingTimestamp,
    MissingLevel,
    UnknownLevel(ParseLevelError),
    MissingTarget,
    UnterminatedTarget(String),
    MissingMessageSeparator,
}

impl ParseError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the line is empty or starts with a space.
    #[must_use]
    pub fn is_missing_timestamp(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTimestamp)
    }

    /// Returns `true` if no level follows the timestamp.
    ///
    /// This includes lines where the timestamp is followed by two spaces.
    #[must_use]
    pub fn is_missing_level(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingLevel)
    }

    /// Returns `true` if the level token is not one of the known uppercase names.
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownLevel(_))
    }

    /// Returns `true` if no target follows the level, or the target is just `:`.
    #[must_use]
    pub fn is_missing_target(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingTarget)
    }

    /// Returns `true` if the target token does not end with `:`.
    #[must_use]
    pub fn is_unterminated_target(&self) -> bool {
        matches!(self.kind, ErrorKind::UnterminatedTarget(_))
    }

    /// Returns `true` if the target's `:` is not followed by a space.
    #[must_use]
    pub fn is_missing_message_separator(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingMessageSeparator)
    }
}

impl From<ParseLevelError> for ParseError {
    fn from(err: ParseLevelError) -> Self {
        Self::new(ErrorKind::UnknownLevel(err))
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::MissingTimestamp => {
                f.write_str("missing timestamp at start of line")?;
            }
            ErrorKind::MissingLevel => f.write_str("missing level after timestamp")?,
            ErrorKind::UnknownLevel(err) => fmt::Display::fmt(err, f)?,
            ErrorKind::MissingTarget => f.write_str("missing target after level")?,
            ErrorKind::UnterminatedTarget(token) => {
                write!(f, "target {token:?} is not followed by ':'")?;
            }
            ErrorKind::MissingMessageSeparator => {
                f.write_str("missing space between target ':' and message")?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
