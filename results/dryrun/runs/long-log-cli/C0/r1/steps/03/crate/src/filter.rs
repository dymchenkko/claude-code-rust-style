//! Selection of which records to count.

use crate::parse::{Level, LogRecord};

/// Which well-formed records to count. The default filter accepts everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only accept records at this level or more severe.
    pub min_level: Option<Level>,
    /// Only accept records whose target starts with this prefix.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Whether `record` passes the filter.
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
            timestamp: "ts",
            level,
            target,
            message: "",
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
        assert!(!filter.matches(&record(Level::Trace, "a")));
        assert!(!filter.matches(&record(Level::Info, "a")));
        assert!(filter.matches(&record(Level::Warn, "a")));
        assert!(filter.matches(&record(Level::Error, "a")));
    }

    #[test]
    fn target_prefix_matches_start_of_target() {
        let filter = Filter {
            target_prefix: Some("http".into()),
            ..Filter::default()
        };
        assert!(filter.matches(&record(Level::Info, "http")));
        assert!(filter.matches(&record(Level::Info, "http.server")));
        assert!(filter.matches(&record(Level::Info, "httpd")));
        assert!(!filter.matches(&record(Level::Info, "db.http")));
        assert!(!filter.matches(&record(Level::Info, "HTTP")));
    }

    #[test]
    fn both_conditions_must_hold() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".into()),
        };
        assert!(filter.matches(&record(Level::Error, "db")));
        assert!(!filter.matches(&record(Level::Info, "db")));
        assert!(!filter.matches(&record(Level::Error, "web")));
    }
}
