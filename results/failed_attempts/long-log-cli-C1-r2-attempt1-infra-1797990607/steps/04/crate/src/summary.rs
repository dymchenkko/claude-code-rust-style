//! Aggregation of parsed log lines into per-level and per-target counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::{Filter, Level, parse_line};

/// Counts of records per level, records per target, and malformed lines.
///
/// Build one with [`Summary::from_text`] or by feeding lines to
/// [`Summary::add_line`], and combine summaries of several files with
/// [`Summary::merge`].
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let text = "\
/// 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
///
/// 2026-11-21T10:00:01Z ERROR db: connection lost
/// garbage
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
    pub fn new() -> Self {
        Self::default()
    }

    /// Summarizes the text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`. See [`Summary::add_line`] for how each
    /// line is counted.
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to this summary.
    pub fn add_text(&mut self, text: &str) {
        self.add_text_filtered(text, &Filter::default());
    }

    /// Adds every line of `text` to this summary, counting only records that
    /// pass `filter`. See [`Summary::add_line_filtered`].
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Reads lines from `reader` until end of input and adds them to this
    /// summary, counting only records that pass `filter`.
    ///
    /// Lines are read one at a time, so the input need not fit in memory.
    /// Lines may end in `\n` or `\r\n`. Bytes that are not valid UTF-8 are
    /// replaced with U+FFFD rather than treated as an error.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error have
    /// already been added.
    pub fn add_reader<R: BufRead>(&mut self, mut reader: R, filter: &Filter) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            let line = String::from_utf8_lossy(&buf);
            let line = line.strip_suffix('\n').unwrap_or(&line);
            let line = line.strip_suffix('\r').unwrap_or(line);
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds a single line, without its line terminator, to this summary.
    ///
    /// Blank lines (empty or whitespace only) are ignored entirely. Any other
    /// line is either counted as a record under its level and target, or
    /// counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`Summary::add_line`], but a well-formed record that does not pass
    /// `filter` is ignored. Malformed lines are always counted, because the
    /// filter cannot be applied to them.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.levels[record.level as usize] += 1;
                // Look up by `&str` first to avoid allocating for known targets.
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

    /// Adds all counts from `other` into this summary.
    pub fn merge(&mut self, other: &Summary) {
        for (count, other_count) in self.levels.iter_mut().zip(other.levels) {
            *count += other_count;
        }
        self.malformed += other.malformed;
        for (target, other_count) in &other.targets {
            match self.targets.get_mut(target) {
                Some(count) => *count += other_count,
                None => {
                    self.targets.insert(target.clone(), *other_count);
                }
            }
        }
    }

    /// Returns the number of records with the given level.
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns `(level, count)` for every level, from least to most severe,
    /// including levels with a count of zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Returns the number of well-formed records.
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, or zero if the
    /// target was never seen.
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` for every target seen, sorted by target.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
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
2026-11-21T10:00:02Z WARN db: slow query
2026-11-21T10:00:03Z ERROR db: connection lost
not a log line
2026-11-21T10:00:04Z info db: lowercase level
";

    #[test]
    fn empty_text_gives_empty_summary() {
        let summary = Summary::from_text("");
        assert_eq!(summary, Summary::new());
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_counts().count(), 0);
        assert!(summary.level_counts().all(|(_, count)| count == 0));
    }

    #[test]
    fn counts_records_per_level() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.level_counts().collect::<Vec<_>>(),
            [
                (Level::Trace, 0),
                (Level::Debug, 0),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(summary.records(), 4);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_records_per_target() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("db", 2), ("http.server", 2)]
        );
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("unknown"), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t info db: m\n");
        assert_eq!(summary.malformed(), 1);
        assert_eq!(summary.target_count("db"), 0);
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
        assert_eq!(summary.level_count(Level::Info), 1);
        assert_eq!(summary.level_count(Level::Warn), 1);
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
        let mut merged = Summary::from_text("t INFO a: m\nt ERROR b: m\nbad\n");
        let other = Summary::from_text("t INFO a: m\nt DEBUG c: m\nbad\nbad\n");
        merged.merge(&other);

        assert_eq!(merged.level_count(Level::Info), 2);
        assert_eq!(merged.level_count(Level::Debug), 1);
        assert_eq!(merged.level_count(Level::Error), 1);
        assert_eq!(merged.malformed(), 3);
        assert_eq!(
            merged.target_counts().collect::<Vec<_>>(),
            [("a", 2), ("b", 1), ("c", 1)]
        );
    }

    #[test]
    fn merge_equals_summarizing_concatenated_text() {
        let first = "t INFO a: m\nbad\nt WARN b: m\n";
        let second = "t WARN b: m\n\nt TRACE c: m\n";
        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
    }

    #[test]
    fn filter_excludes_records_but_not_malformed_lines() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".to_owned()),
        };
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.level_count(Level::Error), 1);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.target_counts().collect::<Vec<_>>(), [("db", 2)]);
    }

    #[test]
    fn add_reader_matches_from_text() {
        let text = format!("{SAMPLE}\r\n\nt INFO x: crlf\r\nt WARN x: no newline");
        let mut summary = Summary::new();
        summary
            .add_reader(text.as_bytes(), &Filter::default())
            .unwrap();
        assert_eq!(summary, Summary::from_text(&text));
    }

    #[test]
    fn add_reader_replaces_invalid_utf8() {
        let input: &[u8] = b"t INFO x: bad \xff byte\n\xff\xfe\n";
        let mut summary = Summary::new();
        summary.add_reader(input, &Filter::default()).unwrap();
        assert_eq!(summary.level_count(Level::Info), 1);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let summary = Summary::from_text(SAMPLE);

        let mut left = summary.clone();
        left.merge(&Summary::new());
        assert_eq!(left, summary);

        let mut right = Summary::new();
        right.merge(&summary);
        assert_eq!(right, summary);
    }
}
