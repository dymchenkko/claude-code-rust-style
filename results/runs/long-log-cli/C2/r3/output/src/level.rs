//! Log severity levels.

use std::error::Error;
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
/// assert_eq!("WARN".parse::<Level>()?, Level::Warn);
/// assert_eq!(Level::Info.to_string(), "INFO");
/// # Ok::<(), logsum::ParseLevelError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very detailed diagnostic output.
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

    /// Parses a level name, ignoring ASCII case, so `"warn"`, `"Warn"` and
    /// `"WARN"` all give [`Level::Warn`].
    ///
    /// Log lines must use the exact uppercase names (see the [`FromStr`]
    /// implementation); this is meant for user input such as command-line
    /// options.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseLevelError`] if `s` is not a level name in any case.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Level;
    ///
    /// assert_eq!(Level::parse_ignore_case("warn")?, Level::Warn);
    /// assert!(Level::parse_ignore_case("warning").is_err());
    /// # Ok::<(), logsum::ParseLevelError>(())
    /// ```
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

    /// Parses a level name. Only the exact uppercase names used in log
    /// lines (`TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`) are accepted.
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
            "unknown level {:?}, expected one of TRACE, DEBUG, INFO, WARN, ERROR",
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
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
    }

    #[test]
    fn parse_round_trips_through_display() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn parse_rejects_wrong_case_and_unknown_names() {
        for input in ["info", "Info", "WARNING", "FATAL", "", " INFO"] {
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
            let lower = level.as_str().to_lowercase();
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
    fn display_respects_padding() {
        assert_eq!(format!("{:<5}|", Level::Info), "INFO |");
    }
}
