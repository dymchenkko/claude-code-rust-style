//! Log severity levels.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Levels are ordered from least to most severe, so `Level::Trace < Level::Error`.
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
    /// Very fine-grained diagnostic information.
    Trace,
    /// Information useful when debugging.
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

    /// Returns the level's name as it appears in log lines, e.g. `"INFO"`.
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

    /// Parses a level name. Only the exact uppercase names are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError::new(s))
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Debug)]
pub struct ParseLevelError {
    found: String,
    backtrace: Backtrace,
}

impl ParseLevelError {
    pub(crate) fn new(found: &str) -> Self {
        Self {
            found: found.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the string that failed to parse.
    #[must_use]
    pub fn found(&self) -> &str {
        &self.found
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level {:?}, expected one of TRACE, DEBUG, INFO, WARN or ERROR",
            self.found
        )
    }
}

impl std::error::Error for ParseLevelError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_by_severity() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
        assert!(Level::ALL.is_sorted());
    }

    #[test]
    fn parse_and_display_round_trip() {
        for level in Level::ALL {
            assert_eq!(level.as_str().parse::<Level>().unwrap(), level);
            assert_eq!(level.to_string(), level.as_str());
        }
    }

    #[test]
    fn parse_rejects_wrong_case_and_unknown_names() {
        for input in ["info", "Info", "WARNING", "FATAL", "", " INFO", "INFO "] {
            let err = input.parse::<Level>().unwrap_err();
            assert_eq!(err.found(), input);
        }
    }

    #[test]
    fn display_honors_padding() {
        assert_eq!(format!("{:<5}|", Level::Info), "INFO |");
    }

    #[test]
    fn error_message_names_the_bad_level() {
        let err = "FATAL".parse::<Level>().unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"unknown level "FATAL", expected one of TRACE, DEBUG, INFO, WARN or ERROR"#
        );
    }
}
