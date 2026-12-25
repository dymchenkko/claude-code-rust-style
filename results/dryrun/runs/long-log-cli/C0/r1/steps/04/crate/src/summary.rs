//! Aggregation of parsed log lines into counts.

use std::collections::BTreeMap;

use crate::filter::Filter;
use crate::parse::{Level, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// Build one from a whole file with [`Summary::from_text`], or line by line
/// with [`Summary::add_line`]. Summaries of several files can be combined with
/// [`Summary::merge`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Indexed by `Level as usize`, which follows severity order.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    targets: BTreeMap<String, u64>,
}

impl Summary {
    /// An empty summary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the text of a log file, one record per line.
    ///
    /// Both `\n` and `\r\n` line endings are accepted.
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// Blank lines (empty or whitespace only) are ignored entirely: they are
    /// neither records nor malformed. Any other line that fails to parse is
    /// counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`Summary::add_text`], but only counts records that pass `filter`.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Like [`Summary::add_line`], but only counts the record if it passes
    /// `filter`. Malformed lines are always counted, whatever the filter;
    /// blank lines are always ignored.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.levels[record.level as usize] += 1;
                match self.targets.get_mut(record.target) {
                    Some(count) => *count += 1,
                    None => {
                        self.targets.insert(record.target.to_owned(), 1);
                    }
                }
            }
            Err(_) => self.malformed += 1,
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

    /// Number of well-formed records at `level`.
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Record counts for every level, from least to most severe (including
    /// levels with a count of zero).
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Total number of well-formed records.
    pub fn total_records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Number of well-formed records with the given target (0 if none).
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Record counts per target, sorted by target name. Only targets that
    /// appeared at least once are included.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets.iter().map(|(t, &c)| (t.as_str(), c))
    }
}

impl Summary {
    /// Renders the level counts as plain text, one `name: count` per line:
    /// `total`, `malformed`, then each level from least to most severe.
    /// `total` is the number of well-formed records (excluding malformed).
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "total: {}\nmalformed: {}\n",
            self.total_records(),
            self.malformed
        );
        for (level, count) in self.level_counts() {
            out.push_str(&format!(
                "{}: {count}\n",
                level.as_str().to_ascii_lowercase()
            ));
        }
        out
    }

    /// Renders the same counts as [`Summary::render_text`] as a single-line
    /// JSON object (without a trailing newline).
    pub fn render_json(&self) -> String {
        let mut out = format!(
            "{{\"total\":{},\"malformed\":{}",
            self.total_records(),
            self.malformed
        );
        for (level, count) in self.level_counts() {
            out.push_str(&format!(
                ",\"{}\":{count}",
                level.as_str().to_ascii_lowercase()
            ));
        }
        out.push('}');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
2026-11-21T10:00:02Z ERROR db: connection lost
this line is garbage
2026-11-21T10:00:03Z INFO db: reconnected

2026-11-21T10:00:04Z info db: lowercase level is malformed
2026-11-21T10:00:05Z DEBUG my_crate::cache: miss
";

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert_eq!(summary.total_records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_counts().count(), 0);
        assert!(summary.level_counts().all(|(_, c)| c == 0));
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_levels_malformed_and_targets() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(summary.level_count(Level::Trace), 0);
        assert_eq!(summary.level_count(Level::Debug), 1);
        assert_eq!(summary.level_count(Level::Info), 2);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.level_count(Level::Error), 1);
        assert_eq!(summary.total_records(), 5);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            vec![("db", 2), ("http.server", 2), ("my_crate::cache", 1)]
        );
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("nope"), 0);
    }

    #[test]
    fn level_counts_are_in_severity_order_and_include_zeros() {
        let summary = Summary::from_text("ts ERROR a: x\nts TRACE a: y\n");
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            vec![
                (Level::Trace, 1),
                (Level::Debug, 0),
                (Level::Info, 0),
                (Level::Warn, 0),
                (Level::Error, 1),
            ]
        );
    }

    #[test]
    fn blank_lines_are_ignored() {
        let summary = Summary::from_text("\n\n   \n\t\n\r\nts INFO a: x\n\n");
        assert_eq!(summary.total_records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("ts INFO a: x\r\nts WARN b: y");
        assert_eq!(summary.total_records(), 2);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_count("a"), 1);
        assert_eq!(summary.target_count("b"), 1);
    }

    #[test]
    fn malformed_lines_do_not_count_toward_targets() {
        let summary = Summary::from_text("ts BOGUS a: x\nts INFO a x\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.total_records(), 0);
        assert_eq!(summary.target_counts().count(), 0);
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
        let mut a = Summary::from_text("ts INFO web: x\nts ERROR db: y\ngarbage\n");
        let b = Summary::from_text("ts INFO db: z\nts WARN cache: w\nmore garbage\n");
        a.merge(&b);
        assert_eq!(a.level_count(Level::Info), 2);
        assert_eq!(a.level_count(Level::Warn), 1);
        assert_eq!(a.level_count(Level::Error), 1);
        assert_eq!(a.malformed(), 2);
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
    fn merge_with_empty_is_identity_and_order_does_not_matter() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("ts TRACE x: y\nbad\n");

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
    #[test]
    fn filter_by_min_level() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.level_count(Level::Info), 0);
        assert_eq!(summary.level_count(Level::Debug), 0);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.level_count(Level::Error), 1);
        assert_eq!(summary.total_records(), 2);
        // Malformed lines are counted regardless of the filter.
        assert_eq!(summary.malformed(), 2);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            vec![("db", 1), ("http.server", 1)]
        );
    }

    #[test]
    fn filter_by_target_prefix() {
        let filter = Filter {
            target_prefix: Some("http".into()),
            ..Filter::default()
        };
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.total_records(), 2);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            vec![("http.server", 2)]
        );
    }

    #[test]
    fn default_filter_counts_everything() {
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &Filter::default());
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn renders_text() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.render_text(),
            "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
        );
    }

    #[test]
    fn renders_json() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.render_json(),
            r#"{"total":5,"malformed":2,"trace":0,"debug":1,"info":2,"warn":1,"error":1}"#
        );
        assert_eq!(
            Summary::new().render_json(),
            r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
        );
    }
}
