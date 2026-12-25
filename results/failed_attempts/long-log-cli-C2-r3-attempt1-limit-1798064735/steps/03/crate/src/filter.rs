//! Selection of which records to count.

use crate::level::Level;
use crate::record::LogRecord;

/// Decides which records a [`Summary`](crate::Summary) counts.
///
/// The default filter accepts every record. Each condition that is set
/// narrows the selection further; a record must satisfy all of them.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().with_min_level(Level::Warn).with_target_prefix("http");
///
/// assert!(filter.matches(&parse_line("ts ERROR http.server: boom")?));
/// assert!(!filter.matches(&parse_line("ts INFO http.server: ok")?));
/// assert!(!filter.matches(&parse_line("ts ERROR db: boom")?));
/// # Ok::<(), logsum::ParseLineError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Filter {
    min_level: Option<Level>,
    target_prefix: Option<String>,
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
        self.min_level = Some(level);
        self
    }

    /// Only accepts records whose target starts with `prefix`.
    ///
    /// The comparison is a plain, case-sensitive string prefix match, so
    /// `"http"` matches both `http.server` and `httpclient`.
    #[must_use]
    pub fn with_target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = Some(prefix.into());
        self
    }

    /// Returns the minimum level, if one is set.
    #[must_use]
    pub fn min_level(&self) -> Option<Level> {
        self.min_level
    }

    /// Returns the target prefix, if one is set.
    #[must_use]
    pub fn target_prefix(&self) -> Option<&str> {
        self.target_prefix.as_deref()
    }

    /// Returns `true` if `record` passes every condition of this filter.
    #[must_use]
    pub fn matches(&self, record: &LogRecord<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level() >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target().starts_with(prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_line;

    fn matches(filter: &Filter, line: &str) -> bool {
        filter.matches(&parse_line(line).expect("test line should parse"))
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::new();
        assert_eq!(filter.min_level(), None);
        assert_eq!(filter.target_prefix(), None);
        for level in Level::ALL {
            assert!(matches(&filter, &format!("ts {level} any: m")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().with_min_level(Level::Warn);
        assert!(!matches(&filter, "ts TRACE t: m"));
        assert!(!matches(&filter, "ts DEBUG t: m"));
        assert!(!matches(&filter, "ts INFO t: m"));
        assert!(matches(&filter, "ts WARN t: m"));
        assert!(matches(&filter, "ts ERROR t: m"));
    }

    #[test]
    fn target_prefix_matches_start_of_target() {
        let filter = Filter::new().with_target_prefix("http");
        assert!(matches(&filter, "ts INFO http: m"));
        assert!(matches(&filter, "ts INFO http.server: m"));
        assert!(matches(&filter, "ts INFO httpclient: m"));
        assert!(!matches(&filter, "ts INFO my.http: m"));
        assert!(!matches(&filter, "ts INFO HTTP: m"));
        assert!(!matches(&filter, "ts INFO htt: m"));
    }

    #[test]
    fn empty_prefix_matches_every_target() {
        let filter = Filter::new().with_target_prefix("");
        assert!(matches(&filter, "ts INFO anything: m"));
    }

    #[test]
    fn conditions_are_combined() {
        let filter = Filter::new()
            .with_min_level(Level::Error)
            .with_target_prefix("db");
        assert!(matches(&filter, "ts ERROR db.pool: m"));
        assert!(!matches(&filter, "ts WARN db.pool: m"));
        assert!(!matches(&filter, "ts ERROR http: m"));
    }
}
