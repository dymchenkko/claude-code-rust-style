//! Log line records and their parser.

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`) severe.
///
/// The ordering allows filtering with comparisons such as `level >= Level::Warn`.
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
    /// Diagnostic output useful while debugging.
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

    /// Returns the uppercase name of the level as it appears in log lines.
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

impl FromStr for Level {
    type Err = ParseError;

    /// Parses an uppercase level name such as `INFO`.
    ///
    /// # Errors
    ///
    /// Returns an error if `s` is not exactly one of `TRACE`, `DEBUG`, `INFO`,
    /// `WARN` or `ERROR`. Lowercase or mixed-case names are rejected.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseError::new(ErrorKind::UnknownLevel(s.to_owned())))
    }
}

/// A single parsed log line.
///
/// The record borrows its text fields from the line it was parsed from; use
/// [`str::to_owned`] on the fields if they must outlive the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    timestamp: &'a str,
    level: Level,
    target: &'a str,
    message: &'a str,
}

impl<'a> Record<'a> {
    /// Returns the timestamp token, exactly as it appeared in the line.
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

    /// Returns the message, which is everything after the target; may be empty.
    #[must_use]
    pub const fn message(&self) -> &'a str {
        self.message
    }
}

/// Parses one log line of the form `<timestamp> <LEVEL> <target>: <message>`.
///
/// A single trailing line terminator (`\n` or `\r\n`) is ignored, so lines can
/// be passed with or without it. A line ending directly after the target's `:`
/// is accepted as having an empty message. See the [crate docs](crate) for the
/// full format.
///
/// # Examples
///
/// ```
/// use logsum::{Level, parse_line};
///
/// let record = parse_line("2026-11-21T10:00:00Z ERROR db.pool: connection lost")?;
/// assert_eq!(record.level(), Level::Error);
/// assert_eq!(record.target(), "db.pool");
///
/// let err = parse_line("2026-11-21T10:00:00Z NOTICE db.pool: hi").unwrap_err();
/// assert!(err.to_string().contains("NOTICE"));
/// # Ok::<(), logsum::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] describing why the line is malformed when
///
/// - the line is empty,
/// - the timestamp, level or target is missing or empty (which includes fields
///   separated by more than one space),
/// - the level is not one of the five recognized uppercase names,
/// - the target is not immediately followed by `:`.
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = strip_line_ending(line);
    if line.is_empty() {
        return Err(ParseError::new(ErrorKind::Empty));
    }

    let (timestamp, rest) = split_field(line);
    require(timestamp, Field::Timestamp)?;
    let (level, rest) = split_field(rest);
    require(level, Field::Level)?;
    let level = level.parse()?;

    let (target, message) = split_field(rest);
    require(target, Field::Target)?;
    let target = target
        .strip_suffix(':')
        .ok_or_else(|| ParseError::new(ErrorKind::MissingColon(target.to_owned())))?;
    require(target, Field::Target)?;

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

/// Removes one trailing `\n` or `\r\n`, if present.
fn strip_line_ending(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// Splits `s` at its first space; without a space, the whole of `s` is the field.
fn split_field(s: &str) -> (&str, &str) {
    s.split_once(' ').unwrap_or((s, ""))
}

/// Fails with a missing-field error if `value` is empty.
fn require(value: &str, field: Field) -> Result<(), ParseError> {
    if value.is_empty() {
        Err(ParseError::new(ErrorKind::MissingField(field)))
    } else {
        Ok(())
    }
}

/// The structural fields of a log line, used in error reporting.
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

#[derive(Debug)]
enum ErrorKind {
    Empty,
    MissingField(Field),
    UnknownLevel(String),
    MissingColon(String),
}

/// Error returned when a log line or level name is malformed.
///
/// Its [`Display`] output is a human-readable reason, for example
/// `unknown level "NOTICE"` or `target "db.pool" is not followed by ':'`.
/// The output is a single line, suitable for per-line diagnostics. A backtrace
/// is captured when `RUST_BACKTRACE` is set; it is available via
/// [`ParseError::backtrace`] and the [`Debug`] output.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ParseError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// It is empty unless backtraces are enabled, e.g. via `RUST_BACKTRACE=1`.
    #[must_use]
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    /// Returns `true` if the line was empty.
    #[must_use]
    pub fn is_empty_line(&self) -> bool {
        matches!(self.kind, ErrorKind::Empty)
    }

    /// Returns `true` if the timestamp, level or target was missing or empty.
    #[must_use]
    pub fn is_missing_field(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingField(_))
    }

    /// Returns `true` if the level was not a recognized level name.
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownLevel(_))
    }

    /// Returns `true` if the target was not immediately followed by `:`.
    #[must_use]
    pub fn is_missing_colon(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingColon(_))
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Empty => f.write_str("line is empty")?,
            ErrorKind::MissingField(field) => write!(f, "missing {field}")?,
            ErrorKind::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            )?,
            ErrorKind::MissingColon(target) => {
                write!(f, "target {target:?} is not followed by ':'")?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
