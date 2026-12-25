//! Log severity levels.

use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Levels are ordered from least to most severe, so `Level::Trace < Level::Error`.
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Warn > Level::Info);
/// assert_eq!("ERROR".parse::<Level>()?, Level::Error);
/// assert_eq!(Level::Debug.to_string(), "DEBUG");
/// # Ok::<(), logsum::ParseLevelError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very fine-grained diagnostic information.
    Trace,
    /// Diagnostic information useful while debugging.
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

    /// Returns the level's name as it appears in log lines, e.g. `"WARN"`.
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

    /// Parses a level name ignoring ASCII case, so `"warn"`, `"Warn"` and `"WARN"` all give
    /// [`Level::Warn`].
    ///
    /// Use this for user input such as command-line flags. Log lines themselves must use the
    /// uppercase names; see [`FromStr`](#impl-FromStr-for-Level).
    ///
    /// # Errors
    ///
    /// Returns a [`ParseLevelError`] if `s` is not a level name in any case.
    pub fn parse_ignore_case(s: &str) -> Result<Self, ParseLevelError> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str().eq_ignore_ascii_case(s))
            .ok_or_else(|| ParseLevelError {
                input: s.to_owned(),
            })
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

impl FromStr for Level {
    type Err = ParseLevelError;

    /// Parses a level name. Only the exact uppercase names (`TRACE`, `DEBUG`, `INFO`, `WARN`,
    /// `ERROR`) are accepted.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError {
                input: s.to_owned(),
            })
    }
}

/// The error returned when a string is not a valid [`Level`] name.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    fn names_round_trip() {
        for level in Level::ALL {
            assert_eq!(level.as_str().parse::<Level>(), Ok(level));
            assert_eq!(level.to_string(), level.as_str());
        }
    }

    #[test]
    fn rejects_non_uppercase_and_unknown_names() {
        for input in ["info", "Info", "WARNING", "", " INFO", "FATAL"] {
            let err = input.parse::<Level>().unwrap_err();
            assert_eq!(err.input(), input);
        }
    }

    #[test]
    fn parse_ignore_case_accepts_any_case() {
        assert_eq!(Level::parse_ignore_case("warn"), Ok(Level::Warn));
        assert_eq!(Level::parse_ignore_case("Error"), Ok(Level::Error));
        assert_eq!(Level::parse_ignore_case("tRaCe"), Ok(Level::Trace));
        for level in Level::ALL {
            assert_eq!(Level::parse_ignore_case(level.as_str()), Ok(level));
        }
    }

    #[test]
    fn parse_ignore_case_rejects_unknown_names() {
        for input in ["", "warning", " warn", "fatal"] {
            assert_eq!(Level::parse_ignore_case(input).unwrap_err().input(), input);
        }
    }

    #[test]
    fn display_respects_padding() {
        assert_eq!(format!("{:<5}|", Level::Info), "INFO |");
    }
}
