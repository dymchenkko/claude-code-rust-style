//! Log severity levels.

use std::fmt;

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
    fn token_is_case_sensitive() {
        assert_eq!(Level::from_token("info"), None);
        assert_eq!(Level::from_token("Info"), None);
        assert_eq!(Level::from_token("WARNING"), None);
        assert_eq!(Level::from_token(""), None);
    }
}
