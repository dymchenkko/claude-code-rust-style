//! Selection of which log records to count.

use crate::{Level, LogRecord};

/// Criteria a record must meet to be counted.
///
/// The default filter accepts every record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// If set, only records at this level or more severe are accepted.
    pub min_level: Option<Level>,
    /// If set, only records whose target starts with this prefix are
    /// accepted. The comparison is case-sensitive.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Returns whether `record` meets every criterion of this filter.
    pub fn matches(&self, record: &LogRecord<'_>) -> bool {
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

    fn record(level: Level, target: &str) -> LogRecord<'_> {
        LogRecord {
            timestamp: "t",
            level,
            target,
            message: "m",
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
        assert!(filter.matches(&record(Level::Info, "https")));
        assert!(!filter.matches(&record(Level::Info, "web.http")));
        assert!(!filter.matches(&record(Level::Info, "HTTP")));
    }

    #[test]
    fn empty_prefix_accepts_every_target() {
        let filter = Filter {
            target_prefix: Some(String::new()),
            ..Filter::default()
        };
        assert!(filter.matches(&record(Level::Info, "anything")));
    }

    #[test]
    fn all_criteria_must_match() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".to_owned()),
        };
        assert!(filter.matches(&record(Level::Error, "db.pool")));
        assert!(!filter.matches(&record(Level::Info, "db.pool")));
        assert!(!filter.matches(&record(Level::Error, "http")));
    }
}
