//! Selection of which records to count.

use crate::level::Level;
use crate::record::LogRecord;

/// Criteria a record must meet to be counted in a [`Summary`].
///
/// The default filter accepts every record. Filters only apply to
/// well-formed records; malformed lines are always counted.
///
/// [`Summary`]: crate::Summary
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// If set, only records at this level or more severe are accepted.
    pub min_level: Option<Level>,
    /// If set, only records whose target starts with this prefix are
    /// accepted.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Returns whether `record` passes the filter.
    #[must_use]
    pub fn matches(&self, record: &LogRecord) -> bool {
        self.min_level.is_none_or(|min| record.level >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target.starts_with(prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(level: Level, target: &str) -> LogRecord {
        LogRecord {
            timestamp: "t".to_owned(),
            level,
            target: target.to_owned(),
            message: "m".to_owned(),
        }
    }

    #[test]
    fn default_accepts_everything() {
        let filter = Filter::default();
        for level in Level::ALL {
            assert!(filter.matches(&record(level, "any")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        assert!(!filter.matches(&record(Level::Trace, "x")));
        assert!(!filter.matches(&record(Level::Debug, "x")));
        assert!(!filter.matches(&record(Level::Info, "x")));
        assert!(filter.matches(&record(Level::Warn, "x")));
        assert!(filter.matches(&record(Level::Error, "x")));
    }

    #[test]
    fn target_prefix_matches_start_of_target() {
        let filter = Filter {
            target_prefix: Some("http".to_owned()),
            ..Filter::default()
        };
        assert!(filter.matches(&record(Level::Info, "http")));
        assert!(filter.matches(&record(Level::Info, "http.server")));
        assert!(filter.matches(&record(Level::Info, "httpd")));
        assert!(!filter.matches(&record(Level::Info, "db.http")));
        assert!(!filter.matches(&record(Level::Info, "HTTP.server")));
    }

    #[test]
    fn empty_prefix_matches_everything() {
        let filter = Filter {
            target_prefix: Some(String::new()),
            ..Filter::default()
        };
        assert!(filter.matches(&record(Level::Info, "x")));
    }

    #[test]
    fn both_criteria_must_match() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".to_owned()),
        };
        assert!(filter.matches(&record(Level::Error, "db.pool")));
        assert!(!filter.matches(&record(Level::Info, "db.pool")));
        assert!(!filter.matches(&record(Level::Error, "http")));
    }
}
