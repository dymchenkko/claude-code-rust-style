//! Aggregation of log records into per-level and per-target counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::{Filter, Level, Record, parse_line};

/// Counts of the records in one or more log files.
///
/// A summary tracks how many records were seen at each [`Level`], how many
/// records came from each target, and how many non-blank lines could not be
/// parsed. Summaries of separate files can be combined with
/// [`merge`](Self::merge).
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
/// assert_eq!(summary.level_count(Level::Info), 1);
/// assert_eq!(summary.level_count(Level::Error), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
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
    /// Equivalent to calling [`add_text`](Self::add_text) on an empty summary.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines are separated by `\n` or `\r\n`. Blank lines (empty or containing
    /// only whitespace) are ignored; every other line is counted either as a
    /// record or as malformed.
    pub fn add_text(&mut self, text: &str) {
        self.add_text_filtered(text, &Filter::new());
    }

    /// Adds a single line to the summary.
    ///
    /// A blank line (empty or only whitespace) is ignored. Otherwise the line
    /// is parsed with [`parse_line`] and counted as a record or as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::new());
    }

    /// Like [`add_text`](Self::add_text), but only counts records that pass
    /// `filter`. Malformed lines are always counted.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Like [`add_line`](Self::add_line), but only counts the record if it
    /// passes `filter`. A malformed line is always counted.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if filter.matches(&record) => self.add_record(&record),
            Ok(_) => {}
            Err(_) => self.malformed += 1,
        }
    }

    /// Reads lines from `reader` until end of input, adding each one like
    /// [`add_line_filtered`](Self::add_line_filtered).
    ///
    /// Lines are read one at a time, so the whole input is never held in
    /// memory. Bytes that are not valid UTF-8 are replaced with U+FFFD rather
    /// than causing an error.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error stay
    /// counted.
    pub fn add_reader_filtered<R: BufRead>(
        &mut self,
        mut reader: R,
        filter: &Filter,
    ) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            self.add_line_filtered(&String::from_utf8_lossy(&buf), filter);
        }
    }

    /// Adds an already parsed record to the summary.
    pub fn add_record(&mut self, record: &Record<'_>) {
        self.levels[record.level() as usize] += 1;
        if let Some(count) = self.targets.get_mut(record.target()) {
            *count += 1;
        } else {
            self.targets.insert(record.target().to_owned(), 1);
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// Merging is commutative and associative, so summaries of several files
    /// can be combined in any order with the same result.
    pub fn merge(&mut self, other: Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_insert(0) += count;
        }
    }

    /// Returns the number of records at `level`.
    #[must_use]
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of records at each level, from least to most
    /// severe. Levels with no records are included with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL.into_iter().zip(self.levels)
    }

    /// Returns the total number of successfully parsed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records from `target` (zero if none were seen).
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the number of records per target, sorted by target name.
    /// Only targets that appeared at least once are included.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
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
this is not a log line
2026-11-21T10:00:04Z DEBUG cache: miss
";

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert!(summary.levels().all(|(_, count)| count == 0));
        assert_eq!(summary.targets().count(), 0);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_levels_targets_and_malformed() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.levels().collect::<Vec<_>>(),
            [
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(summary.records(), 5);
        assert_eq!(summary.malformed(), 1);
        assert_eq!(
            summary.targets().collect::<Vec<_>>(),
            [("cache", 1), ("db.pool", 2), ("http.server", 2)]
        );
        assert_eq!(summary.target_count("http.server"), 2);
        assert_eq!(summary.target_count("unknown"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let text = "\n\n   \n\t\r\n2026-11-21T10:00:00Z INFO app: hi\n\n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let text = "2026-11-21T10:00:00Z INFO app: a\r\n2026-11-21T10:00:01Z WARN app: b";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_as_records() {
        let summary = Summary::from_text("2026-11-21T10:00:00Z NOTICE app: hi\n garbage\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.targets().count(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::new();
        summary.add_text(SAMPLE);
        summary.add_text(SAMPLE);
        assert_eq!(summary.records(), 10);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.target_count("db.pool"), 4);
    }

    #[test]
    fn filtered_counts_only_matching_records_but_all_malformed() {
        let mut summary = Summary::new();
        let filter = Filter::new().with_min_level(Level::Warn);
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.level_count(Level::Info), 0);
        assert_eq!(summary.malformed(), 1);
        assert_eq!(summary.targets().collect::<Vec<_>>(), [("db.pool", 2)]);

        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &Filter::new().with_target_prefix("http."));
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn reader_matches_text() {
        let mut summary = Summary::new();
        summary
            .add_reader_filtered(SAMPLE.as_bytes(), &Filter::new())
            .expect("reading from a slice cannot fail");
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn reader_tolerates_invalid_utf8() {
        let mut input = b"2026-11-21T10:00:00Z INFO app: caf\xE9\r\n".to_vec();
        input.extend_from_slice(b"\xFF\xFE\n\n2026-11-21T10:00:01Z WARN app: ok");
        let mut summary = Summary::new();
        summary
            .add_reader_filtered(input.as_slice(), &Filter::new())
            .expect("reading from a slice cannot fail");
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_adds_counts() {
        let mut a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("2026-11-21T11:00:00Z TRACE new.target: x\nbad\n");
        a.merge(b);
        assert_eq!(a.records(), 6);
        assert_eq!(a.level_count(Level::Trace), 1);
        assert_eq!(a.malformed(), 2);
        assert_eq!(a.target_count("new.target"), 1);
        assert_eq!(a.target_count("db.pool"), 2);
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let other = "2026-11-21T11:00:00Z ERROR db.pool: again\n\nnope\n";
        let mut merged = Summary::from_text(SAMPLE);
        merged.merge(Summary::from_text(other));
        assert_eq!(merged, Summary::from_text(&format!("{SAMPLE}{other}")));
    }

    #[test]
    fn merge_is_commutative_and_has_identity() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("2026-11-21T11:00:00Z INFO z: 1\nbad\n");

        let mut ab = a.clone();
        ab.merge(b.clone());
        let mut ba = b;
        ba.merge(a.clone());
        assert_eq!(ab, ba);

        let mut with_empty = a.clone();
        with_empty.merge(Summary::new());
        assert_eq!(with_empty, a);
    }
}
