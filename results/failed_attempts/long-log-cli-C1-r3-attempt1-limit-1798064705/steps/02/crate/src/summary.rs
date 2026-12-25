//! Aggregation of log lines into a [`Summary`].

use std::collections::BTreeMap;

use crate::record::{Level, parse_line};

/// Counts of records and malformed lines across one or more log files.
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
/// 2026-11-21T10:00:01Z ERROR db: connection lost
///
/// not a log line
/// ";
/// let summary = Summary::from_text(text);
/// assert_eq!(summary.level_count(Level::Info), 1);
/// assert_eq!(summary.level_count(Level::Error), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    targets: BTreeMap<String, u64>,
}

impl Summary {
    /// Returns an empty summary.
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
    /// Lines may end in `\n` or `\r\n`; a final line without a terminator is
    /// counted too.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// The line is counted as a record if it parses, ignored if it is blank,
    /// and counted as malformed otherwise. A trailing line terminator is
    /// allowed.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => {
                self.levels[record.level as usize] += 1;
                // Look up before inserting so that only new targets allocate.
                if let Some(count) = self.targets.get_mut(record.target) {
                    *count += 1;
                } else {
                    self.targets.insert(record.target.to_owned(), 1);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// The result is the same as if all lines summarized by `other` had been
    /// added to `self`.
    pub fn merge(&mut self, other: Summary) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_default() += count;
        }
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of records per level, from least to most severe.
    ///
    /// Every level is included, even those with a count of zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Returns the total number of well-formed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of malformed (non-blank, unparsable) lines.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, or 0 if none.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the number of records per target, sorted by target name.
    ///
    /// Only targets with at least one record are included.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z WARN db: slow query
2026-11-21T10:00:03Z ERROR db: connection lost
2026-11-21T10:00:04Z DEBUG cache: miss
garbage
2026-11-21T10:00:05Z info db: lowercase level
";

    #[test]
    fn empty_summary_has_zero_counts() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert!(summary.level_counts().all(|(_, count)| count == 0));
        assert_eq!(summary.target_counts().count(), 0);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_records_per_level() {
        let summary = Summary::from_text(LOG);
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            [
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ],
        );
        assert_eq!(summary.records(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(LOG).malformed(), 2);
    }

    #[test]
    fn counts_records_per_target() {
        let summary = Summary::from_text(LOG);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("cache", 1), ("db", 2), ("http.server", 2)],
        );
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("missing"), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("ts INFO db no colon\nts info db: hi\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.target_counts().count(), 0);
    }

    #[test]
    fn ignores_blank_lines() {
        let text = "\n\nts INFO app: hi\n   \n\t\n\r\nts WARN app: hi\n\n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("ts INFO app: a\r\nts INFO app: b");
        assert_eq!(summary.level_count(Level::Info), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::from_text("ts INFO app: a\n");
        summary.add_text("ts INFO app: b\nbad\n");
        assert_eq!(summary.level_count(Level::Info), 2);
        assert_eq!(summary.target_count("app"), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let first = "ts INFO a: x\nts ERROR b: y\nbad\n";
        let second = "ts ERROR b: z\nts TRACE c: w\n\nworse\n";

        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));

        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
        assert_eq!(merged.level_count(Level::Error), 2);
        assert_eq!(merged.target_count("b"), 2);
        assert_eq!(merged.target_count("c"), 1);
        assert_eq!(merged.malformed(), 2);
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(LOG);

        let mut left = original.clone();
        left.merge(Summary::new());
        assert_eq!(left, original);

        let mut right = Summary::new();
        right.merge(original.clone());
        assert_eq!(right, original);
    }
}
