//! Log severity levels.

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
    /// Something unexpected that does not stop operation.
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

    /// Returns the level as it appears in a log line, e.g. `"INFO"`.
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

    /// Parses a level name, ignoring ASCII case (`"warn"`, `"Warn"`, `"WARN"`).
    ///
    /// Use this for user input such as command-line flags. Log lines
    /// themselves require uppercase names; see the [`FromStr`] impl.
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
                found: s.to_owned(),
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

    /// Parses an uppercase level name such as `"INFO"`.
    ///
    /// Matching is case-sensitive: `"info"` is rejected.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str() == s)
            .ok_or_else(|| ParseLevelError {
                found: s.to_owned(),
            })
    }
}

/// The error returned when a string is not a valid [`Level`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    found: String,
}

impl ParseLevelError {
    /// Returns the text that failed to parse as a level.
    #[must_use]
    pub fn found(&self) -> &str {
        &self.found
    }
}

impl fmt::Display for ParseLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown level {:?}, expected one of TRACE, DEBUG, INFO, WARN, ERROR",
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
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
    }

    #[test]
    fn round_trips_through_text() {
        for level in Level::ALL {
            assert_eq!(level.to_string().parse::<Level>(), Ok(level));
        }
    }

    #[test]
    fn rejects_lowercase_and_unknown_names() {
        for bad in ["info", "Info", "WARNING", "FATAL", "", " INFO"] {
            let err = bad.parse::<Level>().unwrap_err();
            assert_eq!(err.found(), bad);
        }
    }

    #[test]
    fn parse_ignore_case_accepts_any_case() {
        for level in Level::ALL {
            let upper = level.as_str();
            assert_eq!(Level::parse_ignore_case(upper), Ok(level));
            assert_eq!(Level::parse_ignore_case(&upper.to_lowercase()), Ok(level));
        }
        assert_eq!(Level::parse_ignore_case("wArN"), Ok(Level::Warn));
        assert_eq!(
            Level::parse_ignore_case("nope").unwrap_err().found(),
            "nope"
        );
        assert!(Level::parse_ignore_case("").is_err());
        assert!(Level::parse_ignore_case(" warn").is_err());
    }

    #[test]
    fn display_respects_padding() {
        assert_eq!(format!("{:<5}|", Level::Info), "INFO |");
    }
}
