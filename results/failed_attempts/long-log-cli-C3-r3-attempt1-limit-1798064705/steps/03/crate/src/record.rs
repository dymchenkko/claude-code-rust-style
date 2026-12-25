//! Log line parsing: [`Level`], [`Record`] and [`parse_line`].

use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least ([`Trace`](Level::Trace)) to most
/// ([`Error`](Level::Error)) severe.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Warn > Level::Info);
/// assert_eq!(Level::Error.to_string(), "ERROR");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very fine-grained diagnostics.
    Trace,
    /// Diagnostics useful while debugging.
    Debug,
    /// Normal operational messages.
    Info,
    /// Something unexpected that the application recovered from.
    Warn,
    /// A failure.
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

/// Parses a level name case-insensitively, e.g. `"WARN"` or `"warn"`.
///
/// This is meant for user input such as command-line flags. Log lines themselves
/// require the uppercase form, see [`parse_line`].
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert_eq!("warn".parse::<Level>()?, Level::Warn);
/// assert!("notice".parse::<Level>().is_err());
/// # Ok::<(), logsum::ParseLevelError>(())
/// ```
impl FromStr for Level {
    type Err = ParseLevelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError {
                input: s.to_owned(),
            })
    }
}

/// Error returned when parsing a [`Level`] from a string fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    input: String,
}

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level {:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.input
        )
    }
}

impl std::error::Error for ParseLevelError {}

/// Parses the exact uppercase level token used in log lines.
fn parse_level(token: &str) -> Option<Level> {
    match token {
        "TRACE" => Some(Level::Trace),
        "DEBUG" => Some(Level::Debug),
        "INFO" => Some(Level::Info),
        "WARN" => Some(Level::Warn),
        "ERROR" => Some(Level::Error),
        _ => None,
    }
}

/// A single parsed log line.
///
/// The string fields borrow from the line passed to [`parse_line`], so parsing
/// does not allocate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    /// The timestamp token, exactly as written (not validated as a date).
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target, without the trailing `:`.
    pub target: &'a str,
    /// The message; may be empty.
    pub message: &'a str,
}

/// Why a line is malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reason {
    Empty,
    EmptyTimestamp,
    MissingLevel,
    UnknownLevel(String),
    MissingTarget,
    MissingColon,
    EmptyTarget,
    MissingMessageSpace,
}

/// Error returned by [`parse_line`] for a line that doesn't match the log format.
///
/// Its [`Display`](fmt::Display) output is a short, human-readable reason, such as
/// `unknown level "NOTICE"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    reason: Reason,
}

impl ParseError {
    const fn new(reason: Reason) -> Self {
        Self { reason }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reason {
            Reason::Empty => f.write_str("line is empty"),
            Reason::EmptyTimestamp => {
                f.write_str("line starts with a space instead of a timestamp")
            }
            Reason::MissingLevel => f.write_str("missing level after timestamp"),
            Reason::UnknownLevel(level) => write!(f, "unknown level {level:?}"),
            Reason::MissingTarget => f.write_str("missing target after level"),
            Reason::MissingColon => f.write_str("target is not followed by ':'"),
            Reason::EmptyTarget => f.write_str("target is empty"),
            Reason::MissingMessageSpace => f.write_str("missing space after target's ':'"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parses one log line into a [`Record`].
///
/// `line` should not include its line terminator; anything after the target's
/// `: ` separator, including a trailing `\r` or `\n`, becomes part of the message.
/// See the [crate docs](crate) for the exact format.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
/// assert_eq!(record.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(record.level, Level::Info);
/// assert_eq!(record.target, "http.server");
/// assert_eq!(record.message, "request served in 12ms");
/// # Ok::<(), logsum::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found if the line is
/// empty, a field is missing or empty, fields are not separated by single spaces,
/// the level is not one of the five uppercase level names, or the target is not
/// followed by `: `.
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    if line.is_empty() {
        return Err(ParseError::new(Reason::Empty));
    }

    let (timestamp, rest) = line
        .split_once(' ')
        .ok_or(ParseError::new(Reason::MissingLevel))?;
    if timestamp.is_empty() {
        return Err(ParseError::new(Reason::EmptyTimestamp));
    }

    let (level, rest) = rest
        .split_once(' ')
        .ok_or(ParseError::new(Reason::MissingTarget))?;
    let level = parse_level(level)
        .ok_or_else(|| ParseError::new(Reason::UnknownLevel(level.to_owned())))?;

    let Some((target, message)) = rest.split_once(' ') else {
        let reason = if rest.ends_with(':') {
            Reason::MissingMessageSpace
        } else {
            Reason::MissingColon
        };
        return Err(ParseError::new(reason));
    };
    let target = target
        .strip_suffix(':')
        .ok_or(ParseError::new(Reason::MissingColon))
        .and_then(|target| {
            if target.is_empty() {
                Err(ParseError::new(Reason::EmptyTarget))
            } else {
                Ok(target)
            }
        })?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}
