//! Aggregation of parsed log lines into per-level and per-target counts.

use std::collections::BTreeMap;

use crate::filter::Filter;
use crate::record::{Level, parse_line};

/// Counts of the records in one or more log files.
///
/// Build one with [`Summary::from_text`], or start from
/// [`Summary::default`] and feed it with [`Summary::add_text`] or
/// [`Summary::add_line`]. Summaries of separate files can be combined with
/// [`Summary::merge`].
///
/// Blank lines (empty or containing only whitespace) are ignored entirely:
/// they are neither records nor malformed lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    level_counts: [u64; Level::ALL.len()],
    malformed: u64,
    target_counts: BTreeMap<String, u64>,
}

impl Summary {
    /// Summarizes the text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let summary = Summary::from_text(
    ///     "2026-11-21T10:00:00Z INFO http.server: request served in 12ms\n\
    ///      2026-11-21T10:00:01Z WARN http.server: slow request\n\
    ///      not a log line\n",
    /// );
    /// assert_eq!(summary.count(Level::Info), 1);
    /// assert_eq!(summary.count(Level::Warn), 1);
    /// assert_eq!(summary.malformed(), 1);
    /// assert_eq!(summary.target_count("http.server"), 2);
    /// ```
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::default();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    pub fn add_text(&mut self, text: &str) {
        self.add_text_filtered(text, &Filter::default());
    }

    /// Adds every line of `text` to the summary, counting only the records
    /// that `filter` accepts. Malformed lines are always counted.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// A blank line is ignored, a line that [`parse_line`] rejects counts as
    /// malformed, and any other line counts as one record.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Adds a single line to the summary, like [`Summary::add_line`], except
    /// that a record `filter` rejects is ignored. Malformed lines are always
    /// counted, whatever the filter.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.level_counts[record.level as usize] += 1;
                // Avoid allocating a new `String` for targets already seen.
                match self.target_counts.get_mut(record.target) {
                    Some(count) => *count += 1,
                    None => {
                        self.target_counts.insert(record.target.to_owned(), 1);
                    }
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// Merging is commutative and associative, and merging the summaries of
    /// several files gives the same result as summarizing their lines
    /// together.
    pub fn merge(&mut self, other: Summary) {
        for (mine, theirs) in self.level_counts.iter_mut().zip(other.level_counts) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.target_counts {
            *self.target_counts.entry(target).or_default() += count;
        }
    }

    /// Returns the number of records with the given level.
    pub fn count(&self, level: Level) -> u64 {
        self.level_counts[level as usize]
    }

    /// Returns the number of well-formed records, across all levels.
    pub fn records(&self) -> u64 {
        self.level_counts.iter().sum()
    }

    /// Returns the number of malformed lines.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, or 0 if the
    /// target was never seen.
    pub fn target_count(&self, target: &str) -> u64 {
        self.target_counts.get(target).copied().unwrap_or(0)
    }

    /// Returns each target seen with its record count, sorted by target.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> {
        self.target_counts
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
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
garbage
2026-11-21T10:00:03Z ERROR http.server: upstream timed out
2026-11-21T10:00:04Z info db.pool: lowercase level
2026-11-21T10:00:05Z DEBUG cache: miss
";

    fn targets(summary: &Summary) -> Vec<(&str, u64)> {
        summary.targets().collect()
    }

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::default();
        for level in Level::ALL {
            assert_eq!(summary.count(level), 0);
        }
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_count("anything"), 0);
        assert_eq!(targets(&summary), []);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_levels_targets_and_malformed_lines() {
        let summary = Summary::from_text(LOG);
        assert_eq!(summary.count(Level::Trace), 0);
        assert_eq!(summary.count(Level::Debug), 1);
        assert_eq!(summary.count(Level::Info), 2);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.count(Level::Error), 1);
        assert_eq!(summary.records(), 5);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(
            targets(&summary),
            [("cache", 1), ("db.pool", 1), ("http.server", 3)],
        );
    }

    #[test]
    fn malformed_lines_do_not_count_toward_targets() {
        let summary = Summary::from_text("2026-11-21T10:00:00Z FATAL app: boom\n");
        assert_eq!(summary.malformed(), 1);
        assert_eq!(summary.target_count("app"), 0);
        assert_eq!(targets(&summary), []);
    }

    #[test]
    fn ignores_blank_lines() {
        let text = "\n\n   \n\t\r\n2026-11-21T10:00:00Z INFO app: hi\n\n \n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(
            summary,
            Summary::from_text("2026-11-21T10:00:00Z INFO app: hi")
        );
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let unix = "a INFO app: x\nb WARN app: y\n";
        assert_eq!(
            Summary::from_text("a INFO app: x\r\nb WARN app: y\r\n"),
            Summary::from_text(unix)
        );
        assert_eq!(
            Summary::from_text("a INFO app: x\nb WARN app: y"),
            Summary::from_text(unix)
        );
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::from_text(LOG);
        summary.add_text(LOG);
        assert_eq!(summary.count(Level::Info), 4);
        assert_eq!(summary.malformed(), 4);
        assert_eq!(summary.target_count("http.server"), 6);
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut summary = Summary::from_text(LOG);
        summary.merge(Summary::from_text(
            "t TRACE cache: hit\nt ERROR auth: denied\nbad line\n",
        ));
        assert_eq!(summary.count(Level::Trace), 1);
        assert_eq!(summary.count(Level::Error), 2);
        assert_eq!(summary.records(), 7);
        assert_eq!(summary.malformed(), 3);
        assert_eq!(
            targets(&summary),
            [
                ("auth", 1),
                ("cache", 2),
                ("db.pool", 1),
                ("http.server", 3)
            ],
        );
    }

    #[test]
    fn merge_matches_summarizing_concatenated_text() {
        let (first, second) = LOG.split_at(LOG.find("garbage").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(LOG));
    }

    #[test]
    fn merge_is_commutative() {
        let a = Summary::from_text(LOG);
        let b = Summary::from_text("t TRACE cache: hit\nt ERROR auth: denied\nbad\n");
        let mut ab = a.clone();
        ab.merge(b.clone());
        let mut ba = b;
        ba.merge(a);
        assert_eq!(ab, ba);
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(LOG);
        let mut merged = original.clone();
        merged.merge(Summary::default());
        assert_eq!(merged, original);
        let mut from_empty = Summary::default();
        from_empty.merge(original.clone());
        assert_eq!(from_empty, original);
    }

    #[test]
    fn filtered_records_are_not_counted_but_malformed_lines_are() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("http".to_owned()),
        };
        let mut summary = Summary::default();
        summary.add_text_filtered(LOG, &filter);
        assert_eq!(summary.count(Level::Info), 0);
        assert_eq!(summary.count(Level::Warn), 0);
        assert_eq!(summary.count(Level::Error), 1);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(targets(&summary), [("http.server", 1)]);
    }

    #[test]
    fn default_filter_counts_everything() {
        let mut summary = Summary::default();
        summary.add_text_filtered(LOG, &Filter::default());
        assert_eq!(summary, Summary::from_text(LOG));
    }
}
