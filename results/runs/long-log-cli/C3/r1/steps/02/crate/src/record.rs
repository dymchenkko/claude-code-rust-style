//! Parsing of individual log lines into [`Record`]s.

use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least to most severe.
///
/// The ordering allows filtering with comparisons such as
/// `level >= Level::Warn`.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// let level: Level = "WARN".parse()?;
/// assert_eq!(level, Level::Warn);
/// assert!(level > Level::Info);
/// assert_eq!(level.to_string(), "WARN");
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very fine-grained diagnostic output.
    Trace,
    /// Diagnostic output useful during development.
    Debug,
    /// Normal operational messages.
    Info,
    /// Something unexpected that the application recovered from.
    Warn,
    /// A failure that needs attention.
    Error,
}

impl Level {
    /// All levels, from least to most severe.
    pub const ALL: [Self; 5] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
    ];

    /// Returns the level as it appears in a log line, e.g. `"INFO"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseError;

    /// Parses an uppercase level name such as `"ERROR"`.
    ///
    /// Matching is case-sensitive, as in the log format: `"error"` is rejected.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "TRACE" => Ok(Self::Trace),
            "DEBUG" => Ok(Self::Debug),
            "INFO" => Ok(Self::Info),
            "WARN" => Ok(Self::Warn),
            "ERROR" => Ok(Self::Error),
            other => Err(Kind::UnknownLevel(other.to_owned()).into()),
        }
    }
}

/// A single parsed log line.
///
/// A record borrows its fields from the line it was parsed from; it is
/// produced by [`parse_line`]. Its [`Display`](fmt::Display) output
/// reproduces the original line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// Returns the timestamp token, exactly as written in the line.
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
    #[must_use]
    pub fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, i.e. the rest of the line; may be empty.
    #[must_use]
    pub fn message(&self) -> &'a str {
        self.message
    }
}

impl fmt::Display for Record<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {}: {}",
            self.timestamp, self.level, self.target, self.message
        )
    }
}

/// Error returned when a line does not match the log format.
///
/// The [`Display`](fmt::Display) output states why the line is malformed,
/// e.g. ``unknown level `NOTICE`, expected TRACE, DEBUG, INFO, WARN or ERROR``.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Empty,
    EmptyTimestamp,
    MissingLevel,
    UnknownLevel(String),
    MissingTarget,
    TargetWithoutColon(String),
    EmptyTarget,
    MissingMessageSeparator,
}

impl From<Kind> for ParseError {
    fn from(kind: Kind) -> Self {
        Self { kind }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Kind::Empty => f.write_str("line is empty"),
            Kind::EmptyTimestamp => f.write_str("missing timestamp at start of line"),
            Kind::MissingLevel => f.write_str("missing level after timestamp"),
            Kind::UnknownLevel(level) => write!(
                f,
                "unknown level `{level}`, expected TRACE, DEBUG, INFO, WARN or ERROR"
            ),
            Kind::MissingTarget => f.write_str("missing target after level"),
            Kind::TargetWithoutColon(target) => {
                write!(f, "target `{target}` is not followed by `:`")
            }
            Kind::EmptyTarget => f.write_str("target before `:` is empty"),
            Kind::MissingMessageSeparator => f.write_str("missing space after `target:`"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parses one log line into a [`Record`].
///
/// The line should not include its line terminator, as with lines obtained
/// from [`str::lines`] or [`BufRead::lines`](std::io::BufRead::lines); a
/// single trailing `\n` or `\r\n` is nevertheless tolerated and ignored.
///
/// The target is everything up to the first space after the level, minus
/// the final `:`, so Rust-style targets such as `my_app::db:` parse as
/// `my_app::db`. Since the separator after `target:` is required, a line
/// with an empty message must end in `": "`.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:05Z ERROR db: connection lost")?;
/// assert_eq!(record.timestamp(), "2026-11-21T10:00:05Z");
/// assert_eq!(record.level(), Level::Error);
///
/// let err = parse_line("2026-11-21T10:00:05Z NOTICE db: hello").unwrap_err();
/// assert!(err.to_string().contains("unknown level `NOTICE`"));
/// # Ok::<(), logsum::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] describing the problem if the line is empty, or
/// if the timestamp, level, target, the `:` after the target, or the space
/// before the message is missing or invalid.
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = line
        .strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l));
    if line.is_empty() {
        return Err(Kind::Empty.into());
    }

    let (timestamp, rest) = line.split_once(' ').ok_or(Kind::MissingLevel)?;
    if timestamp.is_empty() {
        return Err(Kind::EmptyTimestamp.into());
    }

    let (level, rest) = split_token(rest);
    if level.is_empty() {
        return Err(Kind::MissingLevel.into());
    }
    let level: Level = level.parse()?;

    let (target, message) = split_token(rest.ok_or(Kind::MissingTarget)?);
    if target.is_empty() {
        return Err(Kind::MissingTarget.into());
    }
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| Kind::TargetWithoutColon(target.to_owned()))?;
    if target.is_empty() {
        return Err(Kind::EmptyTarget.into());
    }
    let message = message.ok_or(Kind::MissingMessageSeparator)?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

/// Splits `s` at its first space into the token before it and the remainder
/// after it; the remainder is `None` if `s` contains no space.
fn split_token(s: &str) -> (&str, Option<&str>) {
    match s.split_once(' ') {
        Some((token, rest)) => (token, Some(rest)),
        None => (s, None),
    }
}
