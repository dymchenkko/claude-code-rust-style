//! Selecting which records count towards a summary.

use crate::level::Level;
use crate::record::LogRecord;

/// Criteria a [`LogRecord`] must meet to be counted.
///
/// The default filter accepts every record.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().with_min_level(Level::Warn).with_target_prefix("http");
/// let record = parse_line("2026-11-21T10:00:00Z ERROR http.server: boom")?;
/// assert!(filter.matches(&record));
/// let record = parse_line("2026-11-21T10:00:00Z INFO http.server: ok")?;
/// assert!(!filter.matches(&record));
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    /// Creates a filter that accepts every record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Only accepts records at `level` or more severe.
    #[must_use]
    pub fn with_min_level(mut self, level: Level) -> Self {
        self.min_level = level;
        self
    }

    /// Only accepts records whose target starts with `prefix`.
    ///
    /// This is a plain string prefix: `"http"` matches both `http.server`
    /// and `httpclient`.
    #[must_use]
    pub fn with_target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = prefix.into();
        self
    }

    /// Returns the least severe level accepted.
    #[must_use]
    pub fn min_level(&self) -> Level {
        self.min_level
    }

    /// Returns the required target prefix (empty if any target is accepted).
    #[must_use]
    pub fn target_prefix(&self) -> &str {
        &self.target_prefix
    }

    /// Returns `true` if `record` meets all criteria.
    #[must_use]
    pub fn matches(&self, record: &LogRecord) -> bool {
        record.level() >= self.min_level && record.target().starts_with(&self.target_prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::parse_line;

    fn record(level: Level, target: &str) -> LogRecord {
        parse_line(&format!("t {level} {target}: m")).unwrap()
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::default();
        for level in Level::ALL {
            assert!(filter.matches(&record(level, "any.target")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().with_min_level(Level::Warn);
        let accepted: Vec<_> = Level::ALL
            .into_iter()
            .filter(|&level| filter.matches(&record(level, "app")))
            .collect();
        assert_eq!(accepted, [Level::Warn, Level::Error]);
    }

    #[test]
    fn target_prefix_is_a_plain_prefix() {
        let filter = Filter::new().with_target_prefix("http");
        assert!(filter.matches(&record(Level::Info, "http")));
        assert!(filter.matches(&record(Level::Info, "http.server")));
        assert!(filter.matches(&record(Level::Info, "httpclient")));
        assert!(!filter.matches(&record(Level::Info, "db.http")));
        assert!(!filter.matches(&record(Level::Info, "HTTP.server")));
    }

    #[test]
    fn all_criteria_must_match() {
        let filter = Filter::new()
            .with_min_level(Level::Error)
            .with_target_prefix("db");
        assert!(filter.matches(&record(Level::Error, "db.pool")));
        assert!(!filter.matches(&record(Level::Warn, "db.pool")));
        assert!(!filter.matches(&record(Level::Error, "web")));
    }
}
