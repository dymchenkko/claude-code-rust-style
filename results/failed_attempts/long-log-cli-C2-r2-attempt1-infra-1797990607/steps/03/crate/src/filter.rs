//! Selection of which records to count.

use crate::level::Level;
use crate::record::Record;

/// Decides which records count towards a [`Summary`](crate::Summary).
///
/// The default filter accepts every record. Filters only apply to well-formed records;
/// malformed lines are always counted.
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().with_min_level(Level::Warn).with_target_prefix("db");
/// assert!(filter.matches(&parse_line("t ERROR db.pool: down")?));
/// assert!(!filter.matches(&parse_line("t INFO db.pool: up")?));
/// assert!(!filter.matches(&parse_line("t ERROR http: down")?));
/// # Ok::<(), logsum::MalformedLineError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
    /// This is a plain string prefix: `"http"` matches both `http.server` and `httpd`.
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
    pub fn matches(&self, record: &Record) -> bool {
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
    use crate::record::parse_line;

    fn matches(filter: &Filter, line: &str) -> bool {
        filter.matches(&parse_line(line).unwrap())
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::new();
        for level in Level::ALL {
            assert!(matches(&filter, &format!("t {level} any: m")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().with_min_level(Level::Warn);
        assert!(!matches(&filter, "t TRACE a: m"));
        assert!(!matches(&filter, "t DEBUG a: m"));
        assert!(!matches(&filter, "t INFO a: m"));
        assert!(matches(&filter, "t WARN a: m"));
        assert!(matches(&filter, "t ERROR a: m"));
    }

    #[test]
    fn target_prefix_is_plain_prefix() {
        let filter = Filter::new().with_target_prefix("http");
        assert!(matches(&filter, "t INFO http: m"));
        assert!(matches(&filter, "t INFO http.server: m"));
        assert!(matches(&filter, "t INFO httpd: m"));
        assert!(!matches(&filter, "t INFO db.http: m"));
        assert!(!matches(&filter, "t INFO HTTP: m"));
    }

    #[test]
    fn empty_prefix_accepts_everything() {
        assert!(matches(
            &Filter::new().with_target_prefix(""),
            "t INFO a: m"
        ));
    }

    #[test]
    fn conditions_combine_with_and() {
        let filter = Filter::new()
            .with_min_level(Level::Error)
            .with_target_prefix("db");
        assert!(matches(&filter, "t ERROR db: m"));
        assert!(!matches(&filter, "t WARN db: m"));
        assert!(!matches(&filter, "t ERROR web: m"));
    }
}
