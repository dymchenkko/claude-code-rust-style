use crate::level::Level;
use crate::record::Record;

/// Criteria a [`Record`] must meet to be counted by a [`Summary`](crate::Summary).
///
/// An empty filter ([`Filter::new`]) accepts every record. Each criterion
/// added narrows it further; a record must meet all of them.
///
/// # Examples
///
/// ```
/// use logsum::{Filter, Level, parse_line};
///
/// let filter = Filter::new().min_level(Level::Warn).target_prefix("http.");
///
/// let slow = parse_line("ts WARN http.server: slow request")?;
/// let served = parse_line("ts INFO http.server: request served")?;
/// let db = parse_line("ts ERROR db: connection lost")?;
/// assert!(filter.matches(&slow));
/// assert!(!filter.matches(&served));
/// assert!(!filter.matches(&db));
/// # Ok::<(), logsum::ParseError>(())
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
    pub fn min_level(mut self, level: Level) -> Self {
        self.min_level = Some(level);
        self
    }

    /// Only accepts records whose target starts with `prefix` (case-sensitive).
    ///
    /// The prefix is compared as plain text, so `http` matches both
    /// `http.server` and `httpd`; use `http.` to match only the former.
    #[must_use]
    pub fn target_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.target_prefix = Some(prefix.into());
        self
    }

    /// Returns `true` if `record` meets every criterion of this filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level() >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target().starts_with(prefix))
    }
}
