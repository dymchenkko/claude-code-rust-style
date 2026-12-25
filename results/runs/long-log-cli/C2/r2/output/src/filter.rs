//! Selection of which records to count.

use crate::{Level, Record};

/// Decides which records are counted in a [`Summary`](crate::Summary).
///
/// The default filter accepts every record. Conditions are combined: a record
/// passes only if it meets all of them.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new()
///     .with_min_level(Level::Warn)
///     .with_target_prefix("db.");
///
/// let record = parse_line("2026-11-21T10:00:00Z ERROR db.pool: connection refused")?;
/// assert!(filter.matches(&record));
///
/// let record = parse_line("2026-11-21T10:00:00Z INFO db.pool: ok")?;
/// assert!(!filter.matches(&record));
/// # Ok::<(), logsum::MalformedLineError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    min_level: Level,
    target_prefix: String,
}

impl Filter {
    /// Creates a filter that accepts every record.
    #[must_use]
    pub fn new() -> Self {
        Self {
            min_level: Level::Trace,
            target_prefix: String::new(),
        }
    }

    /// Only accepts records at `level` or more severe.
    #[must_use]
    pub fn with_min_level(mut self, level: Level) -> Self {
        self.min_level = level;
        self
    }

    /// Only accepts records whose target starts with `prefix`.
    ///
    /// The comparison is a plain, case-sensitive string prefix match, so
    /// `"http"` matches both `http.server` and `httpclient`.
    #[must_use]
    pub fn with_target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = prefix.into();
        self
    }

    /// Returns `true` if `record` passes the filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        record.level() >= self.min_level && record.target().starts_with(&self.target_prefix)
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_line;

    fn record(line: &str) -> Record<'_> {
        parse_line(line).expect("test line should parse")
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::default();
        for level in Level::ALL {
            let line = format!("t {level} any.target: m");
            assert!(filter.matches(&record(&line)));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().with_min_level(Level::Warn);
        assert!(!filter.matches(&record("t INFO a: m")));
        assert!(filter.matches(&record("t WARN a: m")));
        assert!(filter.matches(&record("t ERROR a: m")));
    }

    #[test]
    fn target_prefix_is_case_sensitive_prefix() {
        let filter = Filter::new().with_target_prefix("http");
        assert!(filter.matches(&record("t INFO http: m")));
        assert!(filter.matches(&record("t INFO http.server: m")));
        assert!(filter.matches(&record("t INFO httpclient: m")));
        assert!(!filter.matches(&record("t INFO HTTP.server: m")));
        assert!(!filter.matches(&record("t INFO api.http: m")));
    }

    #[test]
    fn conditions_are_combined() {
        let filter = Filter::new()
            .with_min_level(Level::Error)
            .with_target_prefix("db");
        assert!(filter.matches(&record("t ERROR db.pool: m")));
        assert!(!filter.matches(&record("t WARN db.pool: m")));
        assert!(!filter.matches(&record("t ERROR http: m")));
    }
}
