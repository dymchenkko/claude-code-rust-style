//! Aggregation of log lines into summary counts.

use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::parse_line;

/// Counts gathered from one or more log files.
///
/// A summary counts records per [`Level`], records per target, and lines that
/// could not be parsed. Blank lines (empty or whitespace-only) are ignored
/// entirely. Summaries of separate files can be combined with
/// [`Summary::merge`].
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let summary = Summary::from_text(
///     "2026-11-21T10:00:00Z INFO http.server: request served in 12ms\n\
///      2026-11-21T10:00:01Z ERROR db: connection lost\n\
///      \n\
///      garbage\n",
/// );
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 1);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    level_counts: [u64; Level::ALL.len()],
    malformed: u64,
    target_counts: BTreeMap<String, u64>,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the full text of a log file.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines may be separated by `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// Blank lines are ignored; lines that fail to parse are counted as
    /// malformed. A trailing line terminator is allowed, as in
    /// [`parse_line`].
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => {
                self.level_counts[record.level as usize] += 1;
                *self.target_counts.entry(record.target).or_insert(0) += 1;
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into this summary.
    pub fn merge(&mut self, other: &Summary) {
        for (count, other_count) in self.level_counts.iter_mut().zip(other.level_counts) {
            *count += other_count;
        }
        self.malformed += other.malformed;
        for (target, &count) in &other.target_counts {
            match self.target_counts.get_mut(target) {
                Some(existing) => *existing += count,
                None => {
                    self.target_counts.insert(target.clone(), count);
                }
            }
        }
    }

    /// Returns the number of records at `level`.
    #[must_use]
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
    #[must_use]
    pub fn records(&self) -> u64 {
        self.level_counts.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records whose target is `target`.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.target_counts.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` for every target seen, sorted by target name.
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
2026-11-21T10:00:03Z ERROR db: connection lost
this line is not a log record
2026-11-21T10:00:04Z DEBUG cache: miss
";

    #[test]
    fn new_summary_is_empty() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert!(summary.level_counts().all(|(_, count)| count == 0));
        assert_eq!(summary.target_counts().count(), 0);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_records_per_level() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            [
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(summary.records(), 5);
    }

    #[test]
    fn counts_records_per_target() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("cache", 1), ("db", 2), ("http.server", 2)]
        );
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("unknown"), 0);
    }

    #[test]
    fn counts_malformed_lines() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn malformed_lines_do_not_count_as_records_or_targets() {
        let summary = Summary::from_text("t FATAL db: boom\nt INFO db\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.target_counts().count(), 0);
    }

    #[test]
    fn ignores_blank_lines() {
        let summary = Summary::from_text("\n\n   \n\t\nt INFO x: m\n\r\n\n");
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO x: a\r\nt WARN x: b");
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_line_accepts_line_terminator() {
        let mut summary = Summary::new();
        summary.add_line("t INFO x: m\n");
        summary.add_line("\n");
        summary.add_line("\r\n");
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::new();
        summary.add_text("t INFO x: m\n");
        summary.add_text("t INFO x: m\n");
        assert_eq!(summary.count(Level::Info), 2);
        assert_eq!(summary.target_count("x"), 2);
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut first = Summary::from_text("t INFO a: m\nt ERROR shared: m\nbad\n");
        let second = Summary::from_text("t ERROR shared: m\nt TRACE b: m\nbad\nworse\n");
        first.merge(&second);

        assert_eq!(first.count(Level::Trace), 1);
        assert_eq!(first.count(Level::Info), 1);
        assert_eq!(first.count(Level::Error), 2);
        assert_eq!(first.records(), 4);
        assert_eq!(first.malformed(), 3);
        assert_eq!(
            first.target_counts().collect::<Vec<_>>(),
            [("a", 1), ("b", 1), ("shared", 2)]
        );
    }

    #[test]
    fn merge_matches_summarizing_concatenated_text() {
        let first = "t INFO a: m\nnope\n";
        let second = "t WARN a: m\nt DEBUG b: m\n";
        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(SAMPLE);

        let mut merged = original.clone();
        merged.merge(&Summary::new());
        assert_eq!(merged, original);

        let mut merged = Summary::new();
        merged.merge(&original);
        assert_eq!(merged, original);
    }

    #[test]
    fn merge_is_commutative() {
        let a = Summary::from_text("t INFO a: m\nbad\n");
        let b = Summary::from_text(SAMPLE);

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);
    }
}
