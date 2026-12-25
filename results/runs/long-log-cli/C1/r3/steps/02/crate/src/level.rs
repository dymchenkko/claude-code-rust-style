//! Log severity levels.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Variants are ordered from least to most severe, so comparisons such as
/// `level >= Level::Warn` work as expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    /// All levels, from least to most severe.
    pub const ALL: [Level; 5] = [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ];

    /// Returns the level as it appears in a log line, e.g. `"WARN"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "TRACE",
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses a level name. Only the exact uppercase spellings used in log
    /// lines (`TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`) are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or(ParseLevelError)
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseLevelError;

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected one of TRACE, DEBUG, INFO, WARN, ERROR")
    }
}

impl Error for ParseLevelError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_by_severity() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
    }

    #[test]
    fn all_is_sorted() {
        assert!(Level::ALL.is_sorted());
    }

    #[test]
    fn round_trips_through_strings() {
        for level in Level::ALL {
            assert_eq!(level.as_str().parse::<Level>(), Ok(level));
            assert_eq!(level.to_string(), level.as_str());
        }
    }

    #[test]
    fn rejects_unknown_and_wrongly_cased_names() {
        for name in ["", "info", "Info", "WARNING", "FATAL", " INFO", "INFO "] {
            assert_eq!(name.parse::<Level>(), Err(ParseLevelError), "{name:?}");
        }
    }
}
