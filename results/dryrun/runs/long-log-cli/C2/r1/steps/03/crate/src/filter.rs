//! Selection of which records to count.

use crate::level::Level;
use crate::record::Record;

/// Decides which well-formed records a [`Summary`](crate::Summary) counts.
///
/// The default filter accepts every record. Filters only apply to
/// well-formed records; malformed lines are always counted.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().min_level(Level::Warn).target_prefix("http");
/// assert!(filter.matches(&parse_line("t ERROR http.server: boom")?));
/// assert!(!filter.matches(&parse_line("t INFO http.server: ok")?));
/// assert!(!filter.matches(&parse_line("t ERROR db: boom")?));
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    min_level: Option<Level>,
    target_prefix: String,
}

impl Filter {
    /// Creates a filter that accepts every record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Only accepts records at `level` or more severe.
    #[must_use]
    pub fn min_level(mut self, level: Level) -> Self {
        self.min_level = Some(level);
        self
    }

    /// Only accepts records whose target starts with `prefix`.
    ///
    /// The comparison is case-sensitive and does not respect target path
    /// boundaries: the prefix `http` matches both `http.server` and
    /// `httpclient`.
    #[must_use]
    pub fn target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = prefix.into();
        self
    }

    /// Returns `true` if `record` passes the filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level() >= min)
            && record.target().starts_with(&self.target_prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_line;

    fn record(line: &str) -> Record<'_> {
        parse_line(line).unwrap()
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::new();
        for level in Level::ALL {
            let line = format!("t {level} any: x");
            assert!(filter.matches(&record(&line)));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().min_level(Level::Warn);
        assert!(!filter.matches(&record("t TRACE a: x")));
        assert!(!filter.matches(&record("t DEBUG a: x")));
        assert!(!filter.matches(&record("t INFO a: x")));
        assert!(filter.matches(&record("t WARN a: x")));
        assert!(filter.matches(&record("t ERROR a: x")));
    }

    #[test]
    fn target_prefix_matches_start_only() {
        let filter = Filter::new().target_prefix("http");
        assert!(filter.matches(&record("t INFO http: x")));
        assert!(filter.matches(&record("t INFO http.server: x")));
        assert!(filter.matches(&record("t INFO httpclient: x")));
        assert!(!filter.matches(&record("t INFO app.http: x")));
        assert!(!filter.matches(&record("t INFO HTTP: x")));
    }

    #[test]
    fn both_conditions_must_hold() {
        let filter = Filter::new().min_level(Level::Error).target_prefix("db");
        assert!(filter.matches(&record("t ERROR db: x")));
        assert!(!filter.matches(&record("t WARN db: x")));
        assert!(!filter.matches(&record("t ERROR app: x")));
    }
}
