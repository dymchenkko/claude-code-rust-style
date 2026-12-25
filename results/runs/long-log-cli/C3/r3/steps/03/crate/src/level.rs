//! Log severity levels.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least (`Trace`) to most (`Error`) severe.
///
/// The ordering lets callers filter by threshold, e.g. `level >= Level::Warn`.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Error > Level::Warn);
/// assert_eq!(Level::Info.to_string(), "INFO");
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

    /// Returns the level as it appears in log lines, e.g. `"WARN"`.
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

    /// Parses the exact uppercase spelling used in log lines.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == token)
    }

    /// Returns the position of this level in [`Level::ALL`], for array indexing.
    pub(crate) const fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parses a level name case-insensitively, e.g. `"WARN"` or `"warn"`.
///
/// This is meant for user input such as command-line flags. Log lines
/// themselves must use the exact uppercase spelling, see [`parse_line`](crate::parse_line).
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert_eq!("warn".parse::<Level>()?, Level::Warn);
/// assert!("fatal".parse::<Level>().is_err());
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

/// A string that is not the name of a [`Level`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    input: String,
}

impl ParseLevelError {
    /// Returns the rejected input.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level `{}` (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            self.input
        )
    }
}

impl Error for ParseLevelError {}
