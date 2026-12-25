use std::fmt;
use std::str::FromStr;

/// Severity of a log record, ordered from least ([`Trace`]) to most ([`Error`]) severe.
///
/// The ordering lets callers filter by threshold, e.g. `level >= Level::Warn`.
/// In log lines, levels appear in uppercase (`TRACE`, `DEBUG`, `INFO`, `WARN`,
/// `ERROR`); that is also how they are displayed and the only form accepted by
/// [`FromStr`].
///
/// [`Trace`]: Level::Trace
/// [`Error`]: Level::Error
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
/// # Ok::<(), logsum::ParseLevelError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very fine-grained diagnostic detail.
    Trace,
    /// Information useful when debugging.
    Debug,
    /// Normal operational messages.
    Info,
    /// Something unexpected that did not prevent the operation.
    Warn,
    /// A failure.
    Error,
}

impl Level {
    /// All levels, from least to most severe.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Level;
    ///
    /// assert_eq!(Level::ALL.first(), Some(&Level::Trace));
    /// assert_eq!(Level::ALL.last(), Some(&Level::Error));
    /// ```
    pub const ALL: [Self; 5] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
    ];

    /// Returns the uppercase name used for this level in log lines.
    ///
    /// # Examples
    ///
    /// ```
    /// assert_eq!(logsum::Level::Error.as_str(), "ERROR");
    /// ```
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
        f.pad(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses an uppercase level name such as `INFO`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseLevelError`] if `s` is not exactly one of `TRACE`,
    /// `DEBUG`, `INFO`, `WARN` or `ERROR`. Matching is case-sensitive.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "TRACE" => Ok(Self::Trace),
            "DEBUG" => Ok(Self::Debug),
            "INFO" => Ok(Self::Info),
            "WARN" => Ok(Self::Warn),
            "ERROR" => Ok(Self::Error),
            _ => Err(ParseLevelError {
                input: s.to_owned(),
            }),
        }
    }
}

/// Error returned when a string is not a valid [`Level`] name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    input: String,
}

impl ParseLevelError {
    /// Returns the text that failed to parse as a level.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }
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
