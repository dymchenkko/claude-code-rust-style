//! Log severity levels.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Variants are declared from least to most severe, so the derived ordering
/// can be used to compare severities (`Level::Trace < Level::Error`).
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
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "TRACE",
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }

    /// Parses a level name ignoring ASCII case, so `"warn"`, `"Warn"` and
    /// `"WARN"` all give [`Level::Warn`].
    ///
    /// Use this for user input; log lines themselves must use the exact
    /// uppercase names accepted by [`str::parse`].
    ///
    /// # Errors
    ///
    /// Returns a [`ParseLevelError`] if `s` is not a level name.
    pub fn parse_ignore_case(s: &str) -> Result<Level, ParseLevelError> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError {
                input: s.to_owned(),
            })
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses a level name. Matching is exact: only the uppercase names
    /// `TRACE`, `DEBUG`, `INFO`, `WARN` and `ERROR` are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError {
                input: s.to_owned(),
            })
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseLevelError {
    input: String,
}

impl ParseLevelError {
    /// Returns the string that failed to parse.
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
    fn all_is_sorted_and_complete() {
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
        assert_eq!(Level::ALL.len(), 5);
    }

    #[test]
    fn round_trips_through_display_and_from_str() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn parses_uppercase_names() {
        assert_eq!("TRACE".parse(), Ok(Level::Trace));
        assert_eq!("DEBUG".parse(), Ok(Level::Debug));
        assert_eq!("INFO".parse(), Ok(Level::Info));
        assert_eq!("WARN".parse(), Ok(Level::Warn));
        assert_eq!("ERROR".parse(), Ok(Level::Error));
    }

    #[test]
    fn rejects_other_spellings() {
        for input in ["info", "Info", "WARNING", "ERR", "", " INFO", "INFO "] {
            let err = input.parse::<Level>().unwrap_err();
            assert_eq!(err.input(), input);
        }
    }

    #[test]
    fn parse_ignore_case_accepts_any_case() {
        for input in ["warn", "Warn", "WARN", "wArN"] {
            assert_eq!(Level::parse_ignore_case(input), Ok(Level::Warn));
        }
        for level in Level::ALL {
            let lower = level.as_str().to_ascii_lowercase();
            assert_eq!(Level::parse_ignore_case(&lower), Ok(level));
        }
    }

    #[test]
    fn parse_ignore_case_rejects_unknown_names() {
        for input in ["warning", "", " warn", "fatal"] {
            let err = Level::parse_ignore_case(input).unwrap_err();
            assert_eq!(err.input(), input);
        }
    }

    #[test]
    fn error_message_names_the_input() {
        let err = "FATAL".parse::<Level>().unwrap_err();
        assert_eq!(
            err.to_string(),
            "unknown level \"FATAL\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
    }
}
