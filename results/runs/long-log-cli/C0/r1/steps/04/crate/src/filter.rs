//! Selection of which records to count.

use crate::record::{Level, Record};

/// Criteria a record must meet to be counted. The default filter matches
/// every record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only records at this level or more severe.
    pub min_level: Option<Level>,
    /// Only records whose target starts with this prefix (case-sensitive).
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Whether `record` meets every criterion of the filter.
    pub fn matches(&self, record: &Record) -> bool {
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

    fn record(level: Level, target: &str) -> Record {
        Record {
            timestamp: "ts".into(),
            level,
            target: target.into(),
            message: "m".into(),
        }
    }

    #[test]
    fn default_matches_everything() {
        for level in Level::ALL {
            assert!(Filter::default().matches(&record(level, "any")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let f = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        assert!(!f.matches(&record(Level::Trace, "t")));
        assert!(!f.matches(&record(Level::Debug, "t")));
        assert!(!f.matches(&record(Level::Info, "t")));
        assert!(f.matches(&record(Level::Warn, "t")));
        assert!(f.matches(&record(Level::Error, "t")));
    }

    #[test]
    fn target_prefix_matches_start_of_target() {
        let f = Filter {
            target_prefix: Some("http".into()),
            ..Filter::default()
        };
        assert!(f.matches(&record(Level::Info, "http")));
        assert!(f.matches(&record(Level::Info, "http.server")));
        assert!(f.matches(&record(Level::Info, "https")));
        assert!(!f.matches(&record(Level::Info, "db.http")));
        assert!(!f.matches(&record(Level::Info, "HTTP")));
        assert!(!f.matches(&record(Level::Info, "htt")));
    }

    #[test]
    fn both_criteria_must_hold() {
        let f = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".into()),
        };
        assert!(f.matches(&record(Level::Error, "db.pool")));
        assert!(!f.matches(&record(Level::Info, "db.pool")));
        assert!(!f.matches(&record(Level::Error, "web")));
    }
}
