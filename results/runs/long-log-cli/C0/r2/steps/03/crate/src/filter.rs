//! Selecting which records are counted.

use crate::{Level, Record};

/// Which well-formed records to count. The default filter accepts everything.
///
/// Filters apply to records only: malformed lines are always counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only accept records at this level or more severe.
    pub min_level: Option<Level>,
    /// Only accept records whose target starts with this string. This is a
    /// plain string prefix: `"http"` matches both `http.server` and `httpx`.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Whether `record` passes this filter.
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
            timestamp: "ts",
            level,
            target,
            message: "",
        }
    }

    #[test]
    fn default_accepts_everything() {
        let f = Filter::default();
        for level in Level::ALL {
            assert!(f.matches(&record(level, "any")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let f = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        assert!(!f.matches(&record(Level::Trace, "t")));
        assert!(!f.matches(&record(Level::Info, "t")));
        assert!(f.matches(&record(Level::Warn, "t")));
        assert!(f.matches(&record(Level::Error, "t")));
    }

    #[test]
    fn target_prefix_is_a_string_prefix() {
        let f = Filter {
            target_prefix: Some("http".to_owned()),
            ..Filter::default()
        };
        assert!(f.matches(&record(Level::Info, "http")));
        assert!(f.matches(&record(Level::Info, "http.server")));
        assert!(f.matches(&record(Level::Info, "httpx")));
        assert!(!f.matches(&record(Level::Info, "db")));
        assert!(!f.matches(&record(Level::Info, "app.http")));
        // Case-sensitive.
        assert!(!f.matches(&record(Level::Info, "HTTP")));
    }

    #[test]
    fn both_conditions_must_hold() {
        let f = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".to_owned()),
        };
        assert!(f.matches(&record(Level::Error, "db.pool")));
        assert!(!f.matches(&record(Level::Info, "db.pool")));
        assert!(!f.matches(&record(Level::Error, "http")));
    }
}
