//! Aggregation of many log lines into a [`Summary`].

use std::collections::BTreeMap;

use crate::filter::Filter;
use crate::record::{Level, Record, parse_line};

/// Counts gathered from one or more log files.
///
/// Build one with [`Summary::from_text`] (or [`Summary::new`] plus
/// [`add_text`](Summary::add_text) / [`add_line`](Summary::add_line)), and
/// combine summaries of several files with [`merge`](Summary::merge).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `level_index(level)`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    /// Sorted by target name so iteration order is deterministic.
    targets: BTreeMap<String, u64>,
}

fn level_index(level: Level) -> usize {
    match level {
        Level::Trace => 0,
        Level::Debug => 1,
        Level::Info => 2,
        Level::Warn => 3,
        Level::Error => 4,
    }
}

impl Summary {
    /// An empty summary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the full text of a log file.
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text`. Lines may end in `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        self.add_text_filtered(text, &Filter::default());
    }

    /// Like [`add_text`](Summary::add_text), but only counts records that
    /// pass `filter`. Malformed lines are counted regardless of the filter.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds a single line. Blank lines (empty or whitespace only) are ignored;
    /// lines that fail to parse are counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`add_line`](Summary::add_line), but a well-formed record is only
    /// counted if it passes `filter`. Malformed lines are always counted.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => {
                if filter.matches(&record) {
                    self.add_record(&record);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds an already parsed record.
    pub fn add_record(&mut self, record: &Record) {
        self.levels[level_index(record.level)] += 1;
        match self.targets.get_mut(record.target.as_str()) {
            Some(count) => *count += 1,
            None => {
                self.targets.insert(record.target.clone(), 1);
            }
        }
    }

    /// Adds all counts from `other` into `self`.
    pub fn merge(&mut self, other: &Summary) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, &count) in &other.targets {
            match self.targets.get_mut(target) {
                Some(mine) => *mine += count,
                None => {
                    self.targets.insert(target.clone(), count);
                }
            }
        }
    }

    /// Number of records at exactly `level`.
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level_index(level)]
    }

    /// `(level, count)` for every level, least severe first, including zeros.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Number of well-formed records.
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Number of records with the given target (0 if never seen).
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// `(target, count)` for every target seen, sorted by target name.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets.iter().map(|(t, &c)| (t.as_str(), c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
2026-11-21T10:00:02Z ERROR db: connection lost

2026-11-21T10:00:03Z INFO db: reconnected
this line is garbage
2026-11-21T10:00:04Z info db: lowercase level is malformed
2026-11-21T10:00:05Z DEBUG cache: miss
";

    #[test]
    fn empty_text_gives_empty_summary() {
        let s = Summary::from_text("");
        assert_eq!(s, Summary::new());
        assert_eq!(s.records(), 0);
        assert_eq!(s.malformed(), 0);
        assert_eq!(s.target_counts().count(), 0);
        assert!(s.level_counts().all(|(_, c)| c == 0));
    }

    #[test]
    fn counts_levels() {
        let s = Summary::from_text(SAMPLE);
        assert_eq!(
            s.level_counts().collect::<Vec<_>>(),
            vec![
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(s.level_count(Level::Info), 2);
        assert_eq!(s.records(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_targets_sorted_by_name() {
        let s = Summary::from_text(SAMPLE);
        assert_eq!(
            s.target_counts().collect::<Vec<_>>(),
            vec![("cache", 1), ("db", 2), ("http.server", 2)]
        );
        assert_eq!(s.target_count("db"), 2);
        assert_eq!(s.target_count("nope"), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_toward_targets() {
        let s = Summary::from_text("ts info db: x\nts INFO db x\n");
        assert_eq!(s.malformed(), 2);
        assert_eq!(s.target_count("db"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let s = Summary::from_text("\n\n   \n\t\r\n\r\nts INFO t: m\n\n");
        assert_eq!(s.records(), 1);
        assert_eq!(s.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let s = Summary::from_text("ts INFO t: a\r\nts WARN t: b");
        assert_eq!(s.records(), 2);
        assert_eq!(s.malformed(), 0);
        assert_eq!(s.target_count("t"), 2);
    }

    #[test]
    fn add_line_matches_from_text() {
        let mut s = Summary::new();
        for line in SAMPLE.lines() {
            s.add_line(line);
        }
        assert_eq!(s, Summary::from_text(SAMPLE));
    }

    #[test]
    fn filtered_text_counts_only_matching_records_but_all_malformed() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("http".into()),
        };
        let mut s = Summary::new();
        s.add_text_filtered(SAMPLE, &filter);
        assert_eq!(s.records(), 1);
        assert_eq!(s.level_count(Level::Warn), 1);
        assert_eq!(s.malformed(), 2);
        assert_eq!(
            s.target_counts().collect::<Vec<_>>(),
            vec![("http.server", 1)]
        );
    }

    #[test]
    fn default_filter_matches_unfiltered() {
        let mut s = Summary::new();
        s.add_text_filtered(SAMPLE, &Filter::default());
        assert_eq!(s, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut a = Summary::from_text("ts INFO db: x\nts ERROR web: y\nbad\n");
        let b = Summary::from_text("ts INFO db: z\nts TRACE cache: w\nbad\nworse\n");
        a.merge(&b);
        assert_eq!(a.level_count(Level::Info), 2);
        assert_eq!(a.level_count(Level::Error), 1);
        assert_eq!(a.level_count(Level::Trace), 1);
        assert_eq!(a.records(), 4);
        assert_eq!(a.malformed(), 3);
        assert_eq!(
            a.target_counts().collect::<Vec<_>>(),
            vec![("cache", 1), ("db", 2), ("web", 1)]
        );
    }

    #[test]
    fn merging_equals_summarizing_concatenation() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("this line").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_with_empty_is_identity_and_merge_is_commutative() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("ts WARN other: x\nnope\n");

        let mut with_empty = a.clone();
        with_empty.merge(&Summary::new());
        assert_eq!(with_empty, a);

        let mut empty_with = Summary::new();
        empty_with.merge(&a);
        assert_eq!(empty_with, a);

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);
    }
}
