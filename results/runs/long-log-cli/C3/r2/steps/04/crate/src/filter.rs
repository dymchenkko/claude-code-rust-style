//! Selection of which records a summary counts.

use crate::{Level, Record};

/// Selects records by minimum level and target prefix.
///
/// A new filter matches every record; each setter narrows it further.
/// Filters only apply to well-formed records: a [`Summary`](crate::Summary)
/// counts malformed lines regardless of its filter.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().min_level(Level::Warn).target_prefix("http");
///
/// assert!(filter.matches(&parse_line("t ERROR http.server: down")?));
/// assert!(!filter.matches(&parse_line("t INFO http.server: up")?));
/// assert!(!filter.matches(&parse_line("t ERROR db: down")?));
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    min_level: Level,
    target_prefix: String,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            min_level: Level::Trace,
            target_prefix: String::new(),
        }
    }
}

impl Filter {
    /// Creates a filter that matches every record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Only matches records at `level` or more severe.
    #[must_use]
    pub fn min_level(mut self, level: Level) -> Self {
        self.min_level = level;
        self
    }

    /// Only matches records whose target starts with `prefix`.
    ///
    /// The comparison is a plain, case-sensitive string prefix: `"http"`
    /// matches both `http.server` and `httpclient`. An empty prefix matches
    /// every target.
    #[must_use]
    pub fn target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = prefix.into();
        self
    }

    /// Returns `true` if `record` passes both the level and target criteria.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        record.level() >= self.min_level && record.target().starts_with(&self.target_prefix)
    }
}
