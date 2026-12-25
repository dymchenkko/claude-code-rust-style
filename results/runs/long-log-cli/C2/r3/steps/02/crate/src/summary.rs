//! Aggregation of log lines into summary counts.

use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::{LogRecord, parse_line};

/// Counts of the records in one or more log files.
///
/// A summary counts well-formed records per [`Level`] and per target, and
/// counts malformed lines separately. Blank lines (empty or containing only
/// whitespace) are ignored entirely and do not appear in any count.
///
/// Summaries of separate files can be combined with [`Summary::merge`].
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
/// not a log line
/// ";
/// let summary = Summary::from_text(text);
/// assert_eq!(summary.level_count(Level::Info), 1);
/// assert_eq!(summary.level_count(Level::Error), 1);
/// assert_eq!(summary.malformed_count(), 1);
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

    /// Creates a summary of the given log text.
    ///
    /// This is a shorthand for [`Summary::new`] followed by
    /// [`Summary::add_text`].
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines are split as by [`str::lines`], so both `\n` and `\r\n` line
    /// endings are accepted.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line, without its line terminator, to the summary.
    ///
    /// Blank lines are ignored. Any other line is parsed with
    /// [`parse_line`](crate::parse_line) and counted either as a record or
    /// as malformed. This allows summarizing input line by line, e.g. from
    /// [`BufRead::lines`](std::io::BufRead::lines), without holding a whole
    /// file in memory.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => self.add_record(&record),
            Err(_) => self.malformed += 1,
        }
    }

    /// Counts a single parsed record.
    pub fn add_record(&mut self, record: &LogRecord<'_>) {
        self.levels[record.level() as usize] += 1;
        self.add_target(record.target(), 1);
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// Merging is commutative and associative, so the order in which file
    /// summaries are merged does not affect the result.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let mut total = Summary::from_text("t1 INFO app: a");
    /// total.merge(&Summary::from_text("t2 INFO app: b\nt3 WARN db: c"));
    /// assert_eq!(total.level_count(Level::Info), 2);
    /// assert_eq!(total.target_count("app"), 2);
    /// assert_eq!(total.record_count(), 3);
    /// ```
    pub fn merge(&mut self, other: &Self) {
        for (count, other_count) in self.levels.iter_mut().zip(other.levels) {
            *count += other_count;
        }
        self.malformed += other.malformed;
        for (target, &count) in &other.targets {
            self.add_target(target, count);
        }
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub const fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of records per level, from least to most severe.
    ///
    /// Every level is included, even if its count is zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL.into_iter().zip(self.levels)
    }

    /// Returns the total number of well-formed records.
    #[must_use]
    pub fn record_count(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of malformed (non-blank, unparsable) lines.
    #[must_use]
    pub const fn malformed_count(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, or zero if the
    /// target never appeared.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the number of records per target, sorted by target name.
    ///
    /// Only targets that appeared at least once are included.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }

    /// Returns `true` if nothing has been counted: no records and no
    /// malformed lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.malformed == 0 && self.targets.is_empty()
    }

    fn add_target(&mut self, target: &str, count: u64) {
        // Look up before inserting so that known targets cost no allocation.
        if let Some(existing) = self.targets.get_mut(target) {
            *existing += count;
        } else {
            self.targets.insert(target.to_owned(), count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 9ms
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
2026-11-21T10:00:03Z ERROR db.pool: connection refused
2026-11-21T10:00:04Z DEBUG cache: miss
garbage
2026-11-21T10:00:05Z FATAL app: unknown level
";

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert!(summary.is_empty());
        assert_eq!(summary.record_count(), 0);
        assert_eq!(summary.malformed_count(), 0);
        assert_eq!(summary.target_counts().count(), 0);
        assert!(summary.level_counts().all(|(_, count)| count == 0));
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_records_per_level() {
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
        assert_eq!(summary.record_count(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed_count(), 2);
    }

    #[test]
    fn malformed_lines_do_not_count_as_records_or_targets() {
        let summary = Summary::from_text("t FATAL app: x\nt INFO app no colon");
        assert_eq!(summary.malformed_count(), 2);
        assert_eq!(summary.record_count(), 0);
        assert_eq!(summary.target_count("app"), 0);
        assert!(!summary.is_empty());
    }

    #[test]
    fn counts_records_per_target_sorted_by_name() {
        let summary = Summary::from_text(SAMPLE);
        let targets: Vec<_> = summary.target_counts().collect();
        assert_eq!(targets, [("cache", 1), ("db.pool", 2), ("http.server", 2)]);
        assert_eq!(summary.target_count("db.pool"), 2);
        assert_eq!(summary.target_count("nope"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let text = "\n\n   \n\t\nt INFO app: x\n \r\n\n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.record_count(), 1);
        assert_eq!(summary.malformed_count(), 0);
        assert!(Summary::from_text("\n \n\t\r\n").is_empty());
    }

    #[test]
    fn accepts_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO app: a\r\nt WARN app: b");
        assert_eq!(summary.level_count(Level::Info), 1);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.malformed_count(), 0);
    }

    #[test]
    fn add_line_and_add_text_agree() {
        let mut by_line = Summary::new();
        for line in SAMPLE.lines() {
            by_line.add_line(line);
        }
        assert_eq!(by_line, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut a = Summary::from_text("t INFO app: a\nbad\nt WARN db: b");
        let b = Summary::from_text("t INFO app: c\nt ERROR web: d\nworse");
        a.merge(&b);
        assert_eq!(a.level_count(Level::Info), 2);
        assert_eq!(a.level_count(Level::Warn), 1);
        assert_eq!(a.level_count(Level::Error), 1);
        assert_eq!(a.malformed_count(), 2);
        let targets: Vec<_> = a.target_counts().collect();
        assert_eq!(targets, [("app", 2), ("db", 1), ("web", 1)]);
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("garbage").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_is_commutative_and_empty_is_identity() {
        let a = Summary::from_text("t INFO app: a\nbad");
        let b = Summary::from_text("t ERROR db: b");

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);

        let mut with_empty = a.clone();
        with_empty.merge(&Summary::new());
        assert_eq!(with_empty, a);
        let mut empty = Summary::new();
        empty.merge(&a);
        assert_eq!(empty, a);
    }
}
