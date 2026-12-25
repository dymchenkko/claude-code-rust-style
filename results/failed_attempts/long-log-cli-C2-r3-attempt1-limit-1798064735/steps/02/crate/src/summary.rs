//! Aggregation of many log lines into a [`Summary`].

use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::{LogRecord, try_parse};

/// Counts of the records in one or more log files.
///
/// A summary tracks how many records were seen at each [`Level`], how many
/// records were seen for each target, and how many lines were malformed.
/// Blank lines (empty or whitespace only) are ignored entirely and do not
/// count as malformed.
///
/// Summaries of separate files can be combined with [`merge`](Self::merge) or
/// by collecting them into a new summary.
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
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 1);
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

    /// Creates a summary of the given log file contents.
    ///
    /// This is a shorthand for creating an empty summary and calling
    /// [`add_text`](Self::add_text).
    #[must_use]
    pub fn from_text(text: impl AsRef<str>) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines are separated by `\n` or `\r\n`. See [`add_line`](Self::add_line)
    /// for how each line is counted.
    pub fn add_text(&mut self, text: impl AsRef<str>) {
        for line in text.as_ref().lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// Blank lines are ignored. Lines that [`parse_line`](crate::parse_line)
    /// accepts are counted as records; all other lines are counted as
    /// malformed.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match try_parse(line) {
            Ok(record) => self.add_record(&record),
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds an already parsed record to the summary.
    pub fn add_record(&mut self, record: &LogRecord<'_>) {
        self.levels[record.level() as usize] += 1;
        // Avoid allocating a new key for targets that were already seen.
        if let Some(count) = self.targets.get_mut(record.target()) {
            *count += 1;
        } else {
            self.targets.insert(record.target().to_owned(), 1);
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// Merging the summaries of two texts gives the same result as
    /// summarizing the two texts one after the other.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let mut total = Summary::from_text("t1 WARN db: slow\n");
    /// total.merge(Summary::from_text("t2 WARN db: slower\nt3 INFO http: ok\n"));
    /// assert_eq!(total.count(Level::Warn), 2);
    /// assert_eq!(total.target_count("db"), 2);
    /// assert_eq!(total.target_count("http"), 1);
    /// ```
    pub fn merge(&mut self, other: Self) {
        for (total, count) in self.levels.iter_mut().zip(other.levels) {
            *total += count;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_insert(0) += count;
        }
    }

    /// Returns the number of records at the given level.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of records at each level, from least to most
    /// severe. Levels with no records are included with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL.into_iter().zip(self.levels)
    }

    /// Returns the total number of well-formed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of malformed lines.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records for the given target, or zero if the
    /// target was never seen.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns each target seen with its number of records, sorted by
    /// target name.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }

    /// Returns `true` if the summary has seen no records and no malformed
    /// lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.malformed == 0 && self.records() == 0
    }
}

impl FromIterator<Summary> for Summary {
    /// Merges many summaries into one.
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let files = ["t1 INFO a: x\n", "t2 INFO a: y\nbad\n"];
    /// let total: Summary = files.iter().map(Summary::from_text).collect();
    /// assert_eq!(total.target_count("a"), 2);
    /// assert_eq!(total.malformed(), 1);
    /// ```
    fn from_iter<I: IntoIterator<Item = Summary>>(iter: I) -> Self {
        let mut total = Self::new();
        for summary in iter {
            total.merge(summary);
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_line;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z WARN db: slow query

2026-11-21T10:00:03Z ERROR db: connection lost
this is not a log line
2026-11-21T10:00:04Z DEBUG my_app::cache: miss
2026-11-21T10:00:05Z info http.server: lowercase level
";

    #[test]
    fn empty_summary() {
        let summary = Summary::new();
        assert!(summary.is_empty());
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.targets().count(), 0);
        assert!(summary.levels().all(|(_, n)| n == 0));
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_levels() {
        let summary = Summary::from_text(SAMPLE);
        let levels: Vec<_> = summary.levels().collect();
        assert_eq!(
            levels,
            [
                (Level::Trace, 0),
                (Level::Debug, 1),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(summary.records(), 5);
        assert!(!summary.is_empty());
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_targets_sorted_by_name() {
        let summary = Summary::from_text(SAMPLE);
        let targets: Vec<_> = summary.targets().collect();
        assert_eq!(
            targets,
            [("db", 2), ("http.server", 2), ("my_app::cache", 1)]
        );
        assert_eq!(summary.target_count("db"), 2);
        assert_eq!(summary.target_count("unknown"), 0);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("ts info http: m\nts INFO http m\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.target_count("http"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let summary = Summary::from_text("\n\n   \n\t\n \t \r\n\r\n");
        assert!(summary.is_empty());

        let mut summary = Summary::new();
        summary.add_line("");
        summary.add_line("   ");
        assert!(summary.is_empty());
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("ts INFO a: x\r\nts WARN a: \r\nts ERROR b: z");
        assert_eq!(summary.records(), 3);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.target_count("a"), 2);
    }

    #[test]
    fn add_line_and_add_record_agree_with_add_text() {
        let mut by_line = Summary::new();
        let mut by_record = Summary::new();
        for line in SAMPLE.lines() {
            by_line.add_line(line);
            if let Ok(record) = parse_line(line) {
                by_record.add_record(&record);
            }
        }
        let expected = Summary::from_text(SAMPLE);
        assert_eq!(by_line, expected);
        assert_eq!(
            by_record.levels().collect::<Vec<_>>(),
            expected.levels().collect::<Vec<_>>()
        );
        assert_eq!(
            by_record.targets().collect::<Vec<_>>(),
            expected.targets().collect::<Vec<_>>()
        );
        assert_eq!(by_record.malformed(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::from_text("ts INFO a: x\n");
        summary.add_text(String::from("ts INFO a: y\nbad\n"));
        assert_eq!(summary.count(Level::Info), 2);
        assert_eq!(summary.target_count("a"), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_equals_summarizing_concatenated_text() {
        // Split near the middle, on a line boundary so neither half has a
        // partial line.
        let split = SAMPLE[..SAMPLE.len() / 2].rfind('\n').map_or(0, |i| i + 1);
        let (first, second) = (&SAMPLE[..split], &SAMPLE[split..]);
        assert!(!first.is_empty() && !second.is_empty());

        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_combines_disjoint_and_shared_targets() {
        let mut a = Summary::from_text("ts INFO shared: x\nts INFO only_a: x\nbad\n");
        let b = Summary::from_text("ts ERROR shared: y\nts TRACE only_b: y\nworse\n");
        a.merge(b);
        assert_eq!(
            a.targets().collect::<Vec<_>>(),
            [("only_a", 1), ("only_b", 1), ("shared", 2)]
        );
        assert_eq!(a.count(Level::Info), 2);
        assert_eq!(a.count(Level::Error), 1);
        assert_eq!(a.count(Level::Trace), 1);
        assert_eq!(a.malformed(), 2);
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let original = Summary::from_text(SAMPLE);

        let mut left = original.clone();
        left.merge(Summary::new());
        assert_eq!(left, original);

        let mut right = Summary::new();
        right.merge(original.clone());
        assert_eq!(right, original);
    }

    #[test]
    fn merge_is_order_independent() {
        let a = Summary::from_text("ts INFO x: 1\nbad\n");
        let b = Summary::from_text("ts WARN y: 2\nts WARN x: 3\n");

        let mut ab = a.clone();
        ab.merge(b.clone());
        let mut ba = b;
        ba.merge(a);
        assert_eq!(ab, ba);
    }

    #[test]
    fn collect_merges_all_summaries() {
        let texts = [
            "ts INFO a: 1\n",
            "ts INFO a: 2\nbad\n",
            "",
            "ts ERROR b: 3\n",
        ];
        let total: Summary = texts.iter().map(Summary::from_text).collect();
        assert_eq!(total, Summary::from_text(texts.concat()));
        assert_eq!(Summary::new(), std::iter::empty().collect());
    }

    #[test]
    fn summary_is_thread_safe() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Summary>();
    }
}
