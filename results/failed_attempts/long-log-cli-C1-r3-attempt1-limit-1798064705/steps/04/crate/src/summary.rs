//! Aggregation of log lines into a [`Summary`].

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::record::{Level, Record, parse_line};

/// Criteria a record must meet to be counted in a [`Summary`].
///
/// The default filter accepts every record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// If set, only records at this level or more severe are accepted.
    pub min_level: Option<Level>,
    /// If set, only records whose target starts with this prefix are accepted.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Returns whether `record` meets every criterion of the filter.
    #[must_use]
    pub fn matches(&self, record: &Record<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target.starts_with(prefix))
    }
}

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
        self.add_text_filtered(text, &Filter::default());
    }

    /// Like [`add_text`](Self::add_text), but only counts records that match
    /// `filter`. Malformed lines are always counted.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds every line read from `reader` to the summary, counting only
    /// records that match `filter`. Malformed lines are always counted.
    ///
    /// The input is processed line by line, so it need not fit in memory.
    /// Bytes that are not valid UTF-8 are replaced with U+FFFD before parsing.
    ///
    /// # Errors
    ///
    /// Returns any error from reading. Lines read before the error remain
    /// counted.
    pub fn add_reader<R: BufRead>(&mut self, mut reader: R, filter: &Filter) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            self.add_line_filtered(&String::from_utf8_lossy(&buf), filter);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// The line is counted as a record if it parses, ignored if it is blank,
    /// and counted as malformed otherwise. A trailing line terminator is
    /// allowed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`add_line`](Self::add_line), but only counts the line as a
    /// record if it matches `filter`. Malformed lines are always counted.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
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

    fn filtered(text: &str, filter: &Filter) -> Summary {
        let mut summary = Summary::new();
        summary.add_text_filtered(text, filter);
        summary
    }

    #[test]
    fn default_filter_accepts_everything() {
        assert_eq!(filtered(LOG, &Filter::default()), Summary::from_text(LOG));
    }

    #[test]
    fn min_level_filter_keeps_level_and_above() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            ..Filter::default()
        };
        let summary = filtered(LOG, &filter);
        assert_eq!(summary.level_count(Level::Debug), 0);
        assert_eq!(summary.level_count(Level::Info), 0);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.level_count(Level::Error), 1);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.target_counts().collect::<Vec<_>>(), [("db", 2)]);
    }

    #[test]
    fn target_prefix_filter_matches_prefixes() {
        let text =
            "ts INFO http: a\nts INFO http.server: b\nts INFO httpd: c\nts INFO db.http: d\n";
        let filter = Filter {
            target_prefix: Some("http".to_owned()),
            ..Filter::default()
        };
        let summary = filtered(text, &filter);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("http", 1), ("http.server", 1), ("httpd", 1)],
        );
    }

    #[test]
    fn filters_combine_with_and() {
        let text = "ts ERROR db: a\nts INFO db: b\nts ERROR http: c\n";
        let filter = Filter {
            min_level: Some(Level::Error),
            target_prefix: Some("db".to_owned()),
        };
        let summary = filtered(text, &filter);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.target_count("db"), 1);
    }

    #[test]
    fn malformed_lines_are_counted_regardless_of_filter() {
        let filter = Filter {
            min_level: Some(Level::Error),
            target_prefix: Some("nothing-matches".to_owned()),
        };
        let summary = filtered(LOG, &filter);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 2);
    }

    #[test]
    fn add_reader_matches_add_text() {
        let mut summary = Summary::new();
        summary
            .add_reader(LOG.as_bytes(), &Filter::default())
            .unwrap();
        assert_eq!(summary, Summary::from_text(LOG));
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let input: &[u8] = b"ts INFO app: caf\xe9\nts WARN app: ok\r\n\xff\xfe\n\n";
        let mut summary = Summary::new();
        summary.add_reader(input, &Filter::default()).unwrap();
        assert_eq!(summary.level_count(Level::Info), 1);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 1);
    }
}
