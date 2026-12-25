//! Aggregated statistics over log lines.

use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::{LogRecord, parse_line};

/// Counts of log records by level and target, plus the number of malformed lines.
///
/// Build one from the text of a log file with [`Summary::from_text`], or feed
/// it line by line with [`Summary::add_line`]. Summaries of separate files can
/// be combined with [`Summary::merge`].
///
/// Blank lines (empty or whitespace-only) are ignored entirely: they are
/// neither records nor malformed.
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let text = "\
/// 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
/// 2026-11-21T10:00:01Z ERROR db.pool: connection refused
///
/// garbage
/// ";
/// let summary = Summary::from_text(text);
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    targets: BTreeMap<String, u64>,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines may end in `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds one line to the summary.
    ///
    /// The line is counted as a record if [`parse_line`] accepts it, as
    /// malformed otherwise, and is skipped if it is blank.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => self.add_record(&record),
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds an already parsed record to the summary.
    pub fn add_record(&mut self, record: &LogRecord) {
        self.levels[record.level() as usize] += 1;
        // Avoid allocating a key for targets that were already seen.
        if let Some(count) = self.targets.get_mut(record.target()) {
            *count += 1;
        } else {
            self.targets.insert(record.target().to_owned(), 1);
        }
    }

    /// Adds all counts of `other` to this summary.
    ///
    /// Merging the summaries of several files gives the same result as
    /// summarizing all of their lines together.
    pub fn merge(&mut self, other: Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_insert(0) += count;
        }
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of well-formed records, across all levels.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of malformed lines.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the record count of every target seen, sorted by target name.
    #[must_use]
    pub fn targets(&self) -> impl ExactSizeIterator<Item = (&str, u64)> {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
2026-11-21T10:00:03Z ERROR db.pool: connection refused
2026-11-21T10:00:04Z DEBUG cache: miss
not a log line
2026-11-21T10:00:05Z FATAL app: unknown level
";

    fn level_counts(summary: &Summary) -> Vec<u64> {
        Level::ALL
            .iter()
            .map(|&level| summary.count(level))
            .collect()
    }

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert_eq!(level_counts(&summary), [0; 5]);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.targets().len(), 0);
        assert_eq!(summary.target_count("anything"), 0);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_records_per_level() {
        let summary = Summary::from_text(SAMPLE);
        // Trace, Debug, Info, Warn, Error
        assert_eq!(level_counts(&summary), [0, 1, 2, 1, 1]);
        assert_eq!(summary.records(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_records_per_target_in_name_order() {
        let summary = Summary::from_text(SAMPLE);
        let targets: Vec<_> = summary.targets().collect();
        assert_eq!(targets, [("cache", 1), ("db.pool", 2), ("http.server", 2)]);
        assert_eq!(summary.target_count("db.pool"), 2);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t FATAL app: x\nt INFO app:no-space\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.targets().len(), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let text = "\n\n   \n\t\r\nt INFO app: x\n\n \r\n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO app: x\r\nt WARN app: y");
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_line_matches_from_text() {
        let mut summary = Summary::new();
        for line in SAMPLE.lines() {
            summary.add_line(line);
        }
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut a = Summary::from_text("t INFO web: a\nt ERROR db: b\nbad\n");
        let b = Summary::from_text("t INFO web: c\nt WARN cache: d\nalso bad\n");
        a.merge(b);
        assert_eq!(level_counts(&a), [0, 0, 2, 1, 1]);
        assert_eq!(a.malformed(), 2);
        let targets: Vec<_> = a.targets().collect();
        assert_eq!(targets, [("cache", 1), ("db", 1), ("web", 2)]);
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("2026-11-21T10:00:03Z").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_is_commutative_and_has_identity() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("t TRACE other: x\nbad\n");

        let mut ab = a.clone();
        ab.merge(b.clone());
        let mut ba = b;
        ba.merge(a.clone());
        assert_eq!(ab, ba);

        let mut with_empty = a.clone();
        with_empty.merge(Summary::new());
        assert_eq!(with_empty, a);
    }

    #[test]
    fn summary_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Summary>();
    }
}
