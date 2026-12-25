//! Selection of the records that a summary should count.

use crate::record::{Level, Record};

/// Criteria a [`Record`] must meet to be counted.
///
/// The default filter accepts every record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// If set, only records at this level or more severe are accepted.
    pub min_level: Option<Level>,
    /// If set, only records whose target starts with this prefix are
    /// accepted. The comparison is case-sensitive.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Returns whether `record` meets every criterion of the filter.
    pub fn matches(&self, record: &Record<'_>) -> bool {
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

    fn record(level: Level, target: &str) -> Record<'_> {
        Record {
            timestamp: "t",
            level,
            target,
            message: "m",
        }
    }

    #[test]
    fn default_accepts_everything() {
        for level in Level::ALL {
            assert!(Filter::default().matches(&record(level, "any")));
        }
    }

    #[test]
    fn min_level_accepts_that_level_and_above() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        assert!(!filter.matches(&record(Level::Trace, "app")));
        assert!(!filter.matches(&record(Level::Info, "app")));
        assert!(filter.matches(&record(Level::Warn, "app")));
        assert!(filter.matches(&record(Level::Error, "app")));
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
        assert!(!filter.matches(&record(Level::Info, "api.http")));
        assert!(!filter.matches(&record(Level::Info, "HTTP.server")));
    }

    #[test]
    fn empty_prefix_matches_every_target() {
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
