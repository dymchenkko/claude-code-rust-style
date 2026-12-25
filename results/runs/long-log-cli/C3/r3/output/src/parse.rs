//! Parsing of individual log lines.

use std::error::Error;
use std::fmt;

use crate::Level;

/// A single parsed log line.
///
/// All string fields borrow from the line passed to [`parse_line`], so parsing
/// does not allocate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Record<'a> {
    /// The timestamp token, exactly as written (not validated as a date).
    pub timestamp: &'a str,
    /// The severity level.
    pub level: Level,
    /// The target (component) name, without the trailing `:`.
    pub target: &'a str,
    /// The message text; may be empty.
    pub message: &'a str,
}

/// A log line that does not match the expected format.
///
/// The [`Display`](fmt::Display) output states the reason, e.g.
/// ``unknown level `WARNING` ``. The `is_*` methods allow callers to
/// distinguish the cases programmatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    /// The line is empty (after stripping a line terminator).
    Empty,
    /// A required field is missing or empty, or separated by more than one space.
    Missing(Field),
    /// The level token is not one of the known levels.
    UnknownLevel(String),
    /// The target token is not followed by `:`.
    MissingColon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Timestamp,
    Level,
    Target,
}

impl Field {
    const fn name(self) -> &'static str {
        match self {
            Self::Timestamp => "timestamp",
            Self::Level => "level",
            Self::Target => "target",
        }
    }
}

impl ParseError {
    const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }

    /// Returns `true` if the line was empty.
    #[must_use]
    pub fn is_empty_line(&self) -> bool {
        matches!(self.kind, ErrorKind::Empty)
    }

    /// Returns `true` if the timestamp, level or target was missing or empty.
    ///
    /// This includes fields separated by more than one space, since the
    /// extra space leaves an empty field in between.
    #[must_use]
    pub fn is_missing_field(&self) -> bool {
        matches!(self.kind, ErrorKind::Missing(_))
    }

    /// Returns `true` if the level token was not a recognised level.
    #[must_use]
    pub fn is_unknown_level(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownLevel(_))
    }

    /// Returns `true` if the target was not followed by `:`.
    #[must_use]
    pub fn is_missing_colon(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingColon)
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Empty => f.write_str("empty line"),
            ErrorKind::Missing(field) => write!(f, "missing {}", field.name()),
            ErrorKind::UnknownLevel(token) => write!(
                f,
                "unknown level `{token}` (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            ErrorKind::MissingColon => f.write_str("target is not followed by `: `"),
        }
    }
}

impl Error for ParseError {}

/// Parses one log line into a [`Record`].
///
/// A single trailing `\n` or `\r\n` is ignored, so lines read with
/// [`BufRead::read_line`](std::io::BufRead::read_line) can be passed directly.
/// An empty message may be written either as `target: ` or as `target:` at the
/// end of the line, since trailing whitespace is often stripped by tools.
///
/// See the [crate documentation](crate) for the full line format.
///
/// # Errors
///
/// Returns a [`ParseError`] if the line is malformed, namely if
///
/// - the line is empty,
/// - the timestamp, level or target is missing or empty (including when
///   fields are separated by more than one space),
/// - the level is not exactly `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR`,
/// - the target is not directly followed by `:` and a space (or the line end).
///
/// # Examples
///
/// ```
/// use logsum::{parse_line, Level};
///
/// let record = parse_line("2026-11-21T10:00:00Z WARN db.pool: pool exhausted")?;
/// assert_eq!(record.timestamp, "2026-11-21T10:00:00Z");
/// assert_eq!(record.level, Level::Warn);
///
/// let err = parse_line("2026-11-21T10:00:00Z WARNING db.pool: pool exhausted").unwrap_err();
/// assert!(err.is_unknown_level());
/// # Ok::<(), logsum::ParseError>(())
/// ```
pub fn parse_line(line: &str) -> Result<Record<'_>, ParseError> {
    let line = strip_terminator(line);
    if line.is_empty() {
        return Err(ParseError::new(ErrorKind::Empty));
    }

    let (timestamp, rest) = next_field(line, Field::Timestamp)?;
    let (level_token, rest) = next_field(rest, Field::Level)?;
    let level = Level::from_token(level_token)
        .ok_or_else(|| ParseError::new(ErrorKind::UnknownLevel(level_token.to_owned())))?;

    // The target token runs up to the next space (or the line end) and must
    // end in `:`. Splitting on the space first, rather than on the first `:`,
    // keeps targets such as `app::db` intact.
    let (target_token, message) = next_field(rest, Field::Target)?;
    let target = target_token
        .strip_suffix(':')
        .ok_or(ParseError::new(ErrorKind::MissingColon))?;
    if target.is_empty() {
        return Err(ParseError::new(ErrorKind::Missing(Field::Target)));
    }

    Ok(Record {
        timestamp,
        level,
        target,
        message,
    })
}

/// Removes a single trailing `\n` or `\r\n`.
fn strip_terminator(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// Splits off a non-empty field ending at the next space or the end of `input`.
///
/// Returns the field and everything after its terminating space.
fn next_field(input: &str, field: Field) -> Result<(&str, &str), ParseError> {
    let (value, rest) = input.split_once(' ').unwrap_or((input, ""));
    if value.is_empty() {
        return Err(ParseError::new(ErrorKind::Missing(field)));
    }
    Ok((value, rest))
}
