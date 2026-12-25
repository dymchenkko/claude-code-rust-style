//! Selection of which records to count.

use crate::level::Level;
use crate::record::LogRecord;

/// Decides which records a [`Summary`](crate::Summary) counts.
///
/// The default filter accepts every record. Each condition that is set
/// narrows the selection further; a record must satisfy all of them.
///
/// Filters only apply to well-formed records. Malformed lines are always
/// counted, whatever the filter.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().min_level(Level::Warn).target_prefix("db");
/// assert!(filter.matches(&parse_line("t ERROR db.pool: down")?));
/// assert!(!filter.matches(&parse_line("t INFO db.pool: up")?));
/// assert!(!filter.matches(&parse_line("t ERROR http: down")?));
/// # Ok::<(), logsum::ParseLineError>(())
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
    pub const fn min_level(mut self, level: Level) -> Self {
        self.min_level = Some(level);
        self
    }

    /// Only accepts records whose target starts with `prefix`.
    ///
    /// The comparison is a plain, case-sensitive string prefix: `"db"`
    /// matches the targets `db`, `db.pool` and also `dbx`.
    #[must_use]
    pub fn target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = Some(prefix.into());
        self
    }

    /// Returns `true` if `record` satisfies every condition of the filter.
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
    use crate::record::parse_line;

    fn matches(filter: &Filter, line: &str) -> bool {
        filter.matches(&parse_line(line).expect("test line is well-formed"))
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::new();
        for level in Level::ALL {
            assert!(matches(&filter, &format!("t {level} any: x")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter::new().min_level(Level::Warn);
        assert!(!matches(&filter, "t TRACE app: x"));
        assert!(!matches(&filter, "t DEBUG app: x"));
        assert!(!matches(&filter, "t INFO app: x"));
        assert!(matches(&filter, "t WARN app: x"));
        assert!(matches(&filter, "t ERROR app: x"));
    }

    #[test]
    fn target_prefix_matches_start_of_target() {
        let filter = Filter::new().target_prefix("http");
        assert!(matches(&filter, "t INFO http: x"));
        assert!(matches(&filter, "t INFO http.server: x"));
        assert!(!matches(&filter, "t INFO api.http: x"));
        assert!(!matches(&filter, "t INFO HTTP: x"));
        assert!(!matches(&filter, "t INFO htt: x"));
    }

    #[test]
    fn empty_prefix_matches_everything() {
        assert!(matches(&Filter::new().target_prefix(""), "t INFO app: x"));
    }

    #[test]
    fn conditions_combine() {
        let filter = Filter::new().min_level(Level::Error).target_prefix("db");
        assert!(matches(&filter, "t ERROR db: x"));
        assert!(!matches(&filter, "t WARN db: x"));
        assert!(!matches(&filter, "t ERROR app: x"));
    }
}
