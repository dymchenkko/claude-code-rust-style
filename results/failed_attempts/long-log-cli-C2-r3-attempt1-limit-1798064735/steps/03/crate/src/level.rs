//! Log severity levels.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Levels are ordered from least to most severe, so comparisons such as
/// `level >= Level::Warn` select warnings and errors.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Trace < Level::Error);
/// assert_eq!("WARN".parse::<Level>().unwrap(), Level::Warn);
/// assert_eq!(Level::Info.to_string(), "INFO");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very detailed diagnostic output.
    Trace,
    /// Diagnostic output useful when debugging.
    Debug,
    /// Normal operational messages.
    Info,
    /// Something unexpected that the application recovered from.
    Warn,
    /// A failure that needs attention.
    Error,
}

impl Level {
    /// Every level, ordered from least to most severe.
    pub const ALL: [Self; 5] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
    ];

    /// Returns the level as it appears in a log line, e.g. `"WARN"`.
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

    /// Looks up a level by its exact name, without building an error.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == name)
    }

    /// Looks up a level by name, ignoring ASCII case (`warn`, `Warn`, `WARN`).
    pub(crate) fn from_name_ignore_case(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(name))
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses a level name. Only the exact uppercase spellings used in log
    /// lines (`TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`) are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_name(s).ok_or_else(|| ParseLevelError::new(s))
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Debug)]
pub struct ParseLevelError {
    input: String,
    backtrace: Backtrace,
}

impl ParseLevelError {
    pub(crate) fn new(input: &str) -> Self {
        Self {
            input: input.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the string that failed to parse.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_by_severity() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
    }

    #[test]
    fn display_and_parse_round_trip() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>().unwrap(), level);
        }
    }

    #[test]
    fn from_name_ignore_case_accepts_any_case() {
        for (name, level) in [("warn", Level::Warn), ("Error", Level::Error), ("tRaCe", Level::Trace)] {
            assert_eq!(Level::from_name_ignore_case(name), Some(level));
        }
        assert_eq!(Level::from_name_ignore_case("warning"), None);
        assert_eq!(Level::from_name_ignore_case(""), None);
    }

    #[test]
    fn display_respects_padding() {
        assert_eq!(format!("{:<5}|", Level::Info), "INFO |");
    }

    #[test]
    fn parse_rejects_other_spellings() {
        for input in ["info", "Info", "WARNING", "ERR", "", " INFO", "INFO "] {
            let err = input.parse::<Level>().unwrap_err();
            assert_eq!(err.input(), input);
        }
    }

    #[test]
    fn parse_error_message_names_the_input() {
        let err = "FATAL".parse::<Level>().unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"unknown level "FATAL" (expected TRACE, DEBUG, INFO, WARN or ERROR)"#
        );
    }
}
