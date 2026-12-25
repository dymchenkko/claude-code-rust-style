//! Aggregation of log records into summaries.

use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::{Record, parse_line};

/// Aggregate counts over the lines of one or more log files.
///
/// Build one with [`Summary::from_text`] (or [`Summary::add_text`] on a
/// default summary), and combine summaries of several files with
/// [`Summary::merge`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    level_counts: [u64; Level::ALL.len()],
    malformed: u64,
    target_counts: BTreeMap<String, u64>,
}

impl Summary {
    /// Creates an empty summary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the text of a log file.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let summary = Summary::from_text(
    ///     "t1 INFO http: ok\n\
    ///      t2 ERROR db: timeout\n\
    ///      \n\
    ///      garbage\n",
    /// );
    /// assert_eq!(summary.count(Level::Info), 1);
    /// assert_eq!(summary.count(Level::Error), 1);
    /// assert_eq!(summary.malformed(), 1);
    /// assert_eq!(summary.target_count("db"), 1);
    /// ```
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines may end in `\n` or `\r\n`. Blank lines (empty or containing
    /// only whitespace) are ignored entirely; every other line is counted
    /// either as a record or as malformed.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line (without its terminator) to the summary.
    ///
    /// Blank lines are ignored, as in [`Summary::add_text`].
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => self.add_record(&record),
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds an already-parsed record to the summary.
    pub fn add_record(&mut self, record: &Record<'_>) {
        self.level_counts[record.level as usize] += 1;
        // Avoid allocating a new key for targets that have been seen before.
        match self.target_counts.get_mut(record.target) {
            Some(count) => *count += 1,
            None => {
                self.target_counts.insert(record.target.to_owned(), 1);
            }
        }
    }

    /// Adds all counts from `other` into this summary.
    pub fn merge(&mut self, other: Summary) {
        for (count, other_count) in self.level_counts.iter_mut().zip(other.level_counts) {
            *count += other_count;
        }
        self.malformed += other.malformed;
        for (target, other_count) in other.target_counts {
            *self.target_counts.entry(target).or_insert(0) += other_count;
        }
    }

    /// Returns the number of records with the given level.
    pub fn count(&self, level: Level) -> u64 {
        self.level_counts[level as usize]
    }

    /// Returns `(level, count)` for every level, from least to most severe,
    /// including levels with a count of zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.count(level)))
    }

    /// Returns the total number of well-formed records.
    pub fn total_records(&self) -> u64 {
        self.level_counts.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target.
    pub fn target_count(&self, target: &str) -> u64 {
        self.target_counts.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` for every target seen, sorted by target.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.target_counts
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
2026-11-21T10:00:02Z WARN db: slow query
not a log line

2026-11-21T10:00:03Z ERROR db: connection lost
2026-11-21T10:00:04Z info db: wrong case
2026-11-21T10:00:05Z DEBUG cache: miss
";

    #[test]
    fn level_index_matches_declaration_order() {
        for (i, level) in Level::ALL.into_iter().enumerate() {
            assert_eq!(level as usize, i);
        }
    }

    #[test]
    fn empty_text_gives_empty_summary() {
        let summary = Summary::from_text("");
        assert_eq!(summary, Summary::new());
        assert_eq!(summary.total_records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_counts().count(), 0);
    }

    #[test]
    fn counts_levels() {
        let summary = Summary::from_text(SAMPLE);
        let counts: Vec<_> = summary.level_counts().collect();
        assert_eq!(
            counts,
            [
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(summary.total_records(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_targets_in_sorted_order() {
        let summary = Summary::from_text(SAMPLE);
        let targets: Vec<_> = summary.target_counts().collect();
        assert_eq!(targets, [("cache", 1), ("db", 2), ("http.server", 2)]);
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("missing"), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t info db: wrong case\n");
        assert_eq!(summary.malformed(), 1);
        assert_eq!(summary.target_count("db"), 0);
    }

    #[test]
    fn ignores_blank_lines() {
        let summary = Summary::from_text("\n   \n\t\n\r\nt INFO app: hi\n\n");
        assert_eq!(summary.total_records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO app: a\r\nt WARN app: b");
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::new();
        summary.add_text("t INFO app: a\n");
        summary.add_text("t INFO app: b\nbad\n");
        assert_eq!(summary.count(Level::Info), 2);
        assert_eq!(summary.target_count("app"), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut first = Summary::from_text("t INFO a: x\nt ERROR b: y\nbad\n");
        let second = Summary::from_text("t INFO b: x\nt TRACE c: y\nbad\nworse\n");
        first.merge(second);

        assert_eq!(first.count(Level::Info), 2);
        assert_eq!(first.count(Level::Error), 1);
        assert_eq!(first.count(Level::Trace), 1);
        assert_eq!(first.total_records(), 4);
        assert_eq!(first.malformed(), 3);
        let targets: Vec<_> = first.target_counts().collect();
        assert_eq!(targets, [("a", 1), ("b", 2), ("c", 1)]);
    }

    #[test]
    fn merge_equals_summarizing_concatenated_text() {
        let (head, tail) = SAMPLE.split_at(SAMPLE.find("\n\n").unwrap() + 1);
        let mut merged = Summary::from_text(head);
        merged.merge(Summary::from_text(tail));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(SAMPLE);

        let mut merged = original.clone();
        merged.merge(Summary::new());
        assert_eq!(merged, original);

        let mut merged = Summary::new();
        merged.merge(original.clone());
        assert_eq!(merged, original);
    }
}
