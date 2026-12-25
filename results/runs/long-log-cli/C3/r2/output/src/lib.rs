//! Summarize application log files.
//!
//! The core building block is [`parse_line`], which turns a single log line
//! into a [`Record`]. Lines have the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! where
//!
//! - `timestamp` is any non-empty token without spaces (it is not validated
//!   as a date),
//! - `LEVEL` is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR`, in
//!   uppercase (see [`Level`]),
//! - `target` is a non-empty token without spaces, immediately followed by
//!   `:` (the target itself may contain colons, e.g. `app::db:`),
//! - `message` is the rest of the line, possibly empty.
//!
//! Fields are separated by exactly one space (`' '`). The space after the
//! target's colon is required even when the message is empty. Lines that do
//! not follow this format are rejected with a [`ParseError`] describing why.
//!
//! To aggregate a whole file, feed its text to a [`Summary`], which counts
//! records per level and per target as well as malformed lines. Summaries of
//! several files can be combined with [`Summary::merge`], and
//! [`summarize_files`] summarizes many files in parallel.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! assert_eq!(record.message(), "request served in 12ms");
//! # Ok::<(), logsum::ParseError>(())
//! ```

mod files;
mod filter;
mod summary;

#[doc(inline)]
pub use files::{ReadError, summarize_files};
#[doc(inline)]
pub use filter::Filter;
#[doc(inline)]
pub use summary::Summary;

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

/// Severity of a log record, ordered from least to most severe.
///
/// The derived ordering lets callers filter by threshold, e.g.
/// `level >= Level::Warn`.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Trace < Level::Error);
/// assert_eq!(Level::Warn.to_string(), "WARN");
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

    /// Returns the uppercase name used in log lines, e.g. `"INFO"`.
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

impl Display for Level {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parses a level name case-insensitively, e.g. `"WARN"` or `"warn"`.
///
/// This is meant for user input such as command-line options. Log lines
/// themselves are stricter: [`parse_line`] only accepts uppercase names.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert_eq!("warn".parse::<Level>()?, Level::Warn);
/// assert!("loud".parse::<Level>().is_err());
/// # Ok::<(), logsum::ParseLevelError>(())
/// ```
impl FromStr for Level {
    type Err = ParseLevelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError {
                token: s.to_owned(),
            })
    }
}

/// Error returned when parsing a [`Level`] from a string fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    token: String,
}

impl Display for ParseLevelError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level `{}` (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.token
        )
    }
}

impl Error for ParseLevelError {}

/// Maps the exact uppercase level token from a log line to a [`Level`].
fn level_from_token(token: &str) -> Option<Level> {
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
/// All fields borrow from the line passed to [`parse_line`], so parsing does
/// not allocate. Records can only be obtained through [`parse_line`], which
/// guarantees that the timestamp and target are non-empty and contain no
/// spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// Returns the timestamp token exactly as it appeared in the line.
    #[must_use]
    pub const fn timestamp(&self) -> &'a str {
        self.timestamp
    }

    /// Returns the severity level.
    #[must_use]
    pub const fn level(&self) -> Level {
        self.level
    }

    /// Returns the target, without its trailing `:`.
    #[must_use]
    pub const fn target(&self) -> &'a str {
        self.target
    }

    /// Returns the message, i.e. everything after `"<target>: "`; may be empty.
    #[must_use]
    pub const fn message(&self) -> &'a str {
        self.message
    }
}

/// A field of a log line, used to describe where parsing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Timestamp,
    Level,
    Target,
}

impl Display for Field {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Timestamp => "timestamp",
            Self::Level => "level",
            Self::Target => "target",
        })
    }
}

/// The specific reason a line was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    /// The line ended before this field started.
    Missing(Field),
    /// The field is empty, i.e. two separators were adjacent.
    Empty(Field),
    /// The level token is not one of the five known levels.
    UnknownLevel(String),
    /// The target token is not followed by `:`.
    MissingColon,
    /// The target's `:` is not followed by a space.
    MissingMessageSeparator,
}

/// Error returned by [`parse_line`] when a line does not match the log format.
///
/// Its [`Display`] output states why the line is malformed, e.g.
/// ``malformed log line: unknown level `NOTICE` ``.
///
/// Malformed lines are expected input rather than bugs, so this error does
/// not capture a backtrace; that keeps rejecting many lines cheap even when
/// `RUST_BACKTRACE` is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: ErrorKind,
}

impl ParseError {
    const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }

    /// Returns `true` if the level token was not a recognized level.
    #[must_use]
    pub const fn is_unknown_level(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownLevel(_))
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("malformed log line: ")?;
        match &self.kind {
            ErrorKind::Missing(field) => write!(f, "missing {field}"),
            ErrorKind::Empty(field) => {
                write!(
                    f,
                    "empty {field} (fields must be separated by a single space)"
                )
            }
            ErrorKind::UnknownLevel(token) => write!(
                f,
                "unknown level `{token}` (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            ErrorKind::MissingColon => f.write_str("target is not followed by `:`"),
            ErrorKind::MissingMessageSeparator => {
                f.write_str("missing space between `<target>:` and the message")
            }
        }
    }
}

impl Error for ParseError {}

/// Parses one log line into a [`Record`].
///
/// `line` should not include a line terminator; use [`str::lines`] to split
/// input, which strips both `\n` and `\r\n`. See the [crate docs](crate) for
/// the exact format.
///
/// # Errors
///
/// Returns a [`ParseError`] if the line is malformed, namely when
///
/// - the line is empty or ends before the message separator,
/// - the timestamp, level or target is empty (e.g. due to doubled spaces),
/// - the level is not exactly `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR`,
/// - the target is not followed by `:`, or
/// - the `:` after the target is not followed by a space.
///
/// # Examples
///
/// ```
/// use logsum::parse_line;
///
/// let record = parse_line("t0 WARN app::db: ")?;
/// assert_eq!(record.target(), "app::db");
/// assert_eq!(record.message(), "");
///
/// let err = parse_line("t0 NOTICE app: hello").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::ParseError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    use ErrorKind::{Empty, Missing, MissingColon, MissingMessageSeparator, UnknownLevel};

    // Four parts: timestamp, level, `target:`, message. The message is the
    // unsplit remainder, so it keeps any spaces it contains.
    let mut parts = line.splitn(4, ' ');
    let fail = |kind| Err(ParseError::new(kind));

    let timestamp = parts.next().unwrap_or_default();
    if timestamp.is_empty() {
        return fail(if line.is_empty() {
            Missing(Field::Timestamp)
        } else {
            Empty(Field::Timestamp)
        });
    }

    let level = match parts.next() {
        None => return fail(Missing(Field::Level)),
        Some("") => return fail(Empty(Field::Level)),
        Some(token) => match level_from_token(token) {
            Some(level) => level,
            None => return fail(UnknownLevel(token.to_owned())),
        },
    };

    let target = match parts.next() {
        None => return fail(Missing(Field::Target)),
        Some("" | ":") => return fail(Empty(Field::Target)),
        Some(token) => match token.strip_suffix(':') {
            Some(target) => target,
            None => return fail(MissingColon),
        },
    };

    let Some(message) = parts.next() else {
        return fail(MissingMessageSeparator);
    };

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}
