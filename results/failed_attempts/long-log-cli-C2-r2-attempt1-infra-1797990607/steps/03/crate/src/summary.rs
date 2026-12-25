//! Aggregation of many log lines into counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::filter::Filter;
use crate::level::Level;
use crate::record::parse_line;

/// Counts of records per level and per target, plus the number of malformed lines.
///
/// Build one from a whole file with [`Summary::from_text`], or feed lines one at a time with
/// [`Summary::add_line`]. Summaries of several files can be combined with [`Summary::merge`].
///
/// Blank lines (empty or containing only whitespace) are ignored entirely: they are neither
/// records nor malformed.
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
/// assert_eq!(summary.level_count(Level::Info), 1);
/// assert_eq!(summary.level_count(Level::Error), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.records(), 2);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    levels: [u64; Level::ALL.len()],
    targets: BTreeMap<String, u64>,
    malformed: u64,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the full text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to this summary.
    ///
    /// Lines may end in `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds every line read from `reader` to this summary, counting only records accepted by
    /// `filter`.
    ///
    /// Input is read one line at a time, so files of any size can be summarized without
    /// loading them into memory. Bytes that are not valid UTF-8 are replaced with
    /// `U+FFFD REPLACEMENT CHARACTER` before parsing.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error remain counted.
    pub fn add_reader(&mut self, mut reader: impl BufRead, filter: &Filter) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            self.add_line_filtered(&String::from_utf8_lossy(&buf), filter);
        }
    }

    /// Adds a single line to this summary.
    ///
    /// Blank lines are ignored, lines that fail [`parse_line`](crate::parse_line) count as
    /// malformed, and all other lines count towards their level and target.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::new());
    }

    /// Adds a single line to this summary, counting it only if it is accepted by `filter`.
    ///
    /// Blank lines are ignored and malformed lines are always counted, whatever the filter.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.levels[level_index(record.level())] += 1;
                if let Some(count) = self.targets.get_mut(record.target()) {
                    *count += 1;
                } else {
                    self.targets.insert(record.target().to_owned(), 1);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// The result is the same as if all lines summarized by `other` had been added to `self`.
    pub fn merge(&mut self, other: &Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        for (target, &count) in &other.targets {
            if let Some(mine) = self.targets.get_mut(target) {
                *mine += count;
            } else {
                self.targets.insert(target.clone(), count);
            }
        }
        self.malformed += other.malformed;
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level_index(level)]
    }

    /// Returns the count for every level, from least to most severe, including levels with a
    /// count of zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL.into_iter().zip(self.levels)
    }

    /// Returns the number of records with the given target, or zero if none were seen.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the count for every target that was seen, sorted by target name.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }

    /// Returns the number of non-blank lines that could not be parsed.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the total number of successfully parsed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }
}

/// Position of `level` in [`Level::ALL`] and in [`Summary::levels`].
const fn level_index(level: Level) -> usize {
    match level {
        Level::Trace => 0,
        Level::Debug => 1,
        Level::Info => 2,
        Level::Warn => 3,
        Level::Error => 4,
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
2026-11-21T10:00:04Z TRACE cache: lookup
this line is not a log record
2026-11-21T10:00:05Z FATAL db.pool: unknown level
";

    #[test]
    fn level_index_matches_all_order() {
        for (i, level) in Level::ALL.into_iter().enumerate() {
            assert_eq!(level_index(level), i);
        }
    }

    #[test]
    fn empty_summary_has_zero_counts() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_counts().count(), 0);
        assert!(summary.level_counts().all(|(_, n)| n == 0));
        assert_eq!(summary, Summary::from_text(""));
    }

    #[test]
    fn counts_levels_targets_and_malformed() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            [
                (Level::Trace, 1),
                (Level::Debug, 0),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("cache", 1), ("db.pool", 2), ("http.server", 2)]
        );
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.records(), 5);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t FATAL db.pool: x\n");
        assert_eq!(summary.target_count("db.pool"), 0);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn unseen_target_counts_zero() {
        assert_eq!(Summary::from_text(SAMPLE).target_count("nope"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let summary = Summary::from_text("\n\n   \n\t\nt INFO a: m\n\r\n \r\n\n");
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO a: m\r\nt WARN a: m");
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_count("a"), 2);
    }

    #[test]
    fn add_line_and_add_text_match_from_text() {
        let mut by_line = Summary::new();
        for line in SAMPLE.lines() {
            by_line.add_line(line);
        }
        let mut by_text = Summary::new();
        by_text.add_text(SAMPLE);
        assert_eq!(by_line, Summary::from_text(SAMPLE));
        assert_eq!(by_text, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let first = "t INFO a: m\nbad\nt ERROR b: m\n";
        let second = "t INFO a: m\nt DEBUG c: m\n\nalso bad\n";

        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));

        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
        assert_eq!(merged.target_count("a"), 2);
        assert_eq!(merged.target_count("c"), 1);
        assert_eq!(merged.malformed(), 2);
        assert_eq!(merged.records(), 4);
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(SAMPLE);

        let mut merged = original.clone();
        merged.merge(&Summary::new());
        assert_eq!(merged, original);

        let mut empty = Summary::new();
        empty.merge(&original);
        assert_eq!(empty, original);
    }

    #[test]
    fn merge_is_commutative() {
        let a = Summary::from_text("t INFO x: m\nbad\n");
        let b = Summary::from_text("t WARN y: m\nt INFO x: m\n");

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);
    }

    #[test]
    fn filter_skips_records_but_not_malformed_lines() {
        let filter = Filter::new()
            .with_min_level(Level::Warn)
            .with_target_prefix("db");
        let mut summary = Summary::new();
        for line in SAMPLE.lines() {
            summary.add_line_filtered(line, &filter);
        }
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            [
                (Level::Trace, 0),
                (Level::Debug, 0),
                (Level::Info, 0),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("db.pool", 2)]
        );
        assert_eq!(summary.malformed(), 2);
    }

    #[test]
    fn add_reader_matches_from_text() {
        let mut summary = Summary::new();
        summary
            .add_reader(SAMPLE.as_bytes(), &Filter::new())
            .unwrap();
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn add_reader_handles_crlf_blank_lines_and_no_final_newline() {
        let mut summary = Summary::new();
        summary
            .add_reader(
                &b"t INFO a: m\r\n\r\n  \nbad\nt WARN a: m"[..],
                &Filter::new(),
            )
            .unwrap();
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let mut summary = Summary::new();
        summary
            .add_reader(&b"t INFO a: caf\xE9\n\xFF\xFE\n"[..], &Filter::new())
            .unwrap();
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn summary_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Summary>();
    }
}
