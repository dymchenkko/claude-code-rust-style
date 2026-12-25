//! Selection of which records a summary counts.

use crate::{Level, Record};

/// Decides which records count towards a [`Summary`](crate::Summary).
///
/// A record passes if its level is at least the minimum level and its target
/// starts with the target prefix. The default filter passes every record
/// (minimum level `TRACE`, empty prefix).
///
/// # Examples
///
/// ```
/// use logsum::{parse_line, Filter, Level};
///
/// let filter = Filter::new().with_min_level(Level::Warn).with_target_prefix("db.");
///
/// assert!(filter.matches(&parse_line("t ERROR db.pool: refused")?));
/// assert!(!filter.matches(&parse_line("t INFO db.pool: ok")?));
/// assert!(!filter.matches(&parse_line("t ERROR http.server: oops")?));
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Filter {
    min_level: Level,
    target_prefix: String,
}

impl Filter {
    /// Creates a filter that passes every record.
    #[must_use]
    pub fn new() -> Self {
        Self {
            min_level: Level::Trace,
            target_prefix: String::new(),
        }
    }

    /// Only passes records at `level` or more severe.
    #[must_use]
    pub fn with_min_level(mut self, level: Level) -> Self {
        self.min_level = level;
        self
    }

    /// Only passes records whose target starts with `prefix` (case-sensitive).
    #[must_use]
    pub fn with_target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = prefix.into();
        self
    }

    /// Returns the minimum level a record must have.
    #[must_use]
    pub fn min_level(&self) -> Level {
        self.min_level
    }

    /// Returns the prefix a record's target must start with.
    #[must_use]
    pub fn target_prefix(&self) -> &str {
        &self.target_prefix
    }

    /// Returns `true` if `record` passes the filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        record.level >= self.min_level && record.target.starts_with(&self.target_prefix)
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}
