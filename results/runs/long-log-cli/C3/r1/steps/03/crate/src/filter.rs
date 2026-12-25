//! Selection of which records a [`Summary`](crate::Summary) counts.

use crate::{Level, Record};

/// Selects records by minimum level and target prefix.
///
/// A new filter matches every record; each setter narrows it further.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().min_level(Level::Warn).target_prefix("db");
/// assert!(filter.matches(&parse_line("t ERROR db::pool: lost")?));
/// assert!(!filter.matches(&parse_line("t INFO db::pool: ok")?));
/// assert!(!filter.matches(&parse_line("t ERROR http: 500")?));
/// # Ok::<(), logsum::ParseError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    min_level: Option<Level>,
    target_prefix: Option<String>,
}

impl Filter {
    /// Creates a filter that matches every record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Only matches records at `level` or more severe.
    #[must_use]
    pub fn min_level(mut self, level: Level) -> Self {
        self.min_level = Some(level);
        self
    }

    /// Only matches records whose target starts with `prefix`.
    ///
    /// This is a plain string prefix: `"db"` matches `db::pool` but also
    /// `dbx`. An empty prefix matches every target.
    #[must_use]
    pub fn target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = Some(prefix.into());
        self
    }

    /// Returns whether `record` passes the filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level() >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target().starts_with(prefix))
    }
}
