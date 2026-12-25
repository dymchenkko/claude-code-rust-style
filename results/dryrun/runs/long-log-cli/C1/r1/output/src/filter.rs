//! Selection of which records to count.

use crate::level::Level;
use crate::record::Record;

/// Criteria a record must meet to be counted in a [`Summary`].
///
/// The default filter accepts every record.
///
/// [`Summary`]: crate::Summary
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    /// Only records at this level or more severe are accepted.
    pub min_level: Level,
    /// Only records whose target starts with this prefix are accepted. The
    /// empty prefix accepts every target.
    pub target_prefix: String,
}

impl Filter {
    /// Returns whether `record` meets the criteria.
    pub fn matches(&self, record: &Record<'_>) -> bool {
        record.level >= self.min_level && record.target.starts_with(&self.target_prefix)
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            min_level: Level::Trace,
            target_prefix: String::new(),
        }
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
        let filter = Filter::default();
        for level in Level::ALL {
            assert!(filter.matches(&record(level, "any::target")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter {
            min_level: Level::Warn,
            ..Filter::default()
        };
        assert!(!filter.matches(&record(Level::Info, "x")));
        assert!(filter.matches(&record(Level::Warn, "x")));
        assert!(filter.matches(&record(Level::Error, "x")));
    }

    #[test]
    fn target_prefix_is_a_plain_string_prefix() {
        let filter = Filter {
            target_prefix: "app::db".to_owned(),
            ..Filter::default()
        };
        assert!(filter.matches(&record(Level::Info, "app::db")));
        assert!(filter.matches(&record(Level::Info, "app::db::pool")));
        assert!(filter.matches(&record(Level::Info, "app::dbx")));
        assert!(!filter.matches(&record(Level::Info, "app::http")));
        assert!(!filter.matches(&record(Level::Info, "other::app::db")));
    }

    #[test]
    fn both_criteria_must_hold() {
        let filter = Filter {
            min_level: Level::Warn,
            target_prefix: "app".to_owned(),
        };
        assert!(filter.matches(&record(Level::Error, "app")));
        assert!(!filter.matches(&record(Level::Info, "app")));
        assert!(!filter.matches(&record(Level::Error, "lib")));
    }
}
