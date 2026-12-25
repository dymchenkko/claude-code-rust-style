//! Log severity levels.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The severity of a log record.
///
/// Variants are ordered from least to most severe, so comparisons such as
/// `level >= Level::Warn` select warnings and errors.
///
/// # Examples
///
/// ```
/// use logsum::Level;
///
/// assert!(Level::Trace < Level::Debug);
/// assert!(Level::Warn < Level::Error);
/// assert_eq!(Level::Info.to_string(), "INFO");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Very fine-grained diagnostic output.
    Trace,
    /// Diagnostic output useful while debugging.
    Debug,
    /// Routine operational messages.
    Info,
    /// Something unexpected that did not stop the operation.
    Warn,
    /// A failed operation.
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

    /// Matches a level token exactly as written in a log line (uppercase).
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == token)
    }
}

/// Parses a level name case-insensitively, so `"WARN"`, `"warn"` and `"Warn"`
/// all give [`Level::Warn`].
///
/// Note that log lines themselves require the uppercase form; see
/// [`parse_line`](crate::parse_line).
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

/// The error returned when a string is not a level name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseLevelError {
    input: String,
}

impl ParseLevelError {
    /// Returns the string that could not be parsed.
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

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_from_least_to_most_severe() {
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
    }

    #[test]
    fn token_round_trips() {
        for level in Level::ALL {
            assert_eq!(Level::from_token(level.as_str()), Some(level));
            assert_eq!(level.to_string(), level.as_str());
        }
    }

    #[test]
    fn from_str_is_case_insensitive() {
        for level in Level::ALL {
            let upper = level.as_str();
            assert_eq!(upper.parse::<Level>(), Ok(level));
            assert_eq!(upper.to_lowercase().parse::<Level>(), Ok(level));
        }
        assert_eq!("wArN".parse::<Level>(), Ok(Level::Warn));
    }

    #[test]
    fn from_str_rejects_unknown() {
        for bad in ["", "warning", "FATAL", " warn", "warn "] {
            let err = bad.parse::<Level>().unwrap_err();
            assert_eq!(err.input(), bad);
        }
        assert_eq!(
            "fatal".parse::<Level>().unwrap_err().to_string(),
            "unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
    }

    #[test]
    fn token_is_case_sensitive() {
        assert_eq!(Level::from_token("info"), None);
        assert_eq!(Level::from_token("Info"), None);
        assert_eq!(Level::from_token("WARNING"), None);
        assert_eq!(Level::from_token(""), None);
    }
}
