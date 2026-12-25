//! Selection of which records to count.

use crate::level::Level;
use crate::record::Record;

/// Criteria a record must meet to be counted. The default filter matches
/// every record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// If set, only records at this level or more severe match.
    pub min_level: Option<Level>,
    /// If set, only records whose target starts with this string match.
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
    use crate::record::parse_line;

    fn matches(filter: &Filter, line: &str) -> bool {
        filter.matches(&parse_line(line).unwrap())
    }

    #[test]
    fn default_matches_everything() {
        let filter = Filter::default();
        for level in Level::ALL {
            assert!(matches(&filter, &format!("t {level} any.target: m")));
        }
    }

    #[test]
    fn min_level_is_inclusive() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        assert!(!matches(&filter, "t INFO app: m"));
        assert!(matches(&filter, "t WARN app: m"));
        assert!(matches(&filter, "t ERROR app: m"));
    }

    #[test]
    fn target_prefix_is_a_plain_string_prefix() {
        let filter = Filter {
            target_prefix: Some("http".to_owned()),
            ..Filter::default()
        };
        assert!(matches(&filter, "t INFO http: m"));
        assert!(matches(&filter, "t INFO http.server: m"));
        assert!(matches(&filter, "t INFO https: m"));
        assert!(!matches(&filter, "t INFO db.http: m"));
        assert!(!matches(&filter, "t INFO HTTP: m"));
    }

    #[test]
    fn criteria_are_combined() {
        let filter = Filter {
            min_level: Some(Level::Error),
            target_prefix: Some("db".to_owned()),
        };
        assert!(matches(&filter, "t ERROR db: m"));
        assert!(!matches(&filter, "t WARN db: m"));
        assert!(!matches(&filter, "t ERROR http: m"));
    }
}
