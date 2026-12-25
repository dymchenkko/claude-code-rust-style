//! Aggregation of many log lines into a [`Summary`].

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::io::{self, BufRead};

use crate::filter::Filter;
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
        self.add_line_filtered(line, &Filter::new());
    }

    /// Adds a single line to the summary if it passes `filter`.
    ///
    /// Blank lines are ignored. Malformed lines are always counted, whatever
    /// the filter, since they have no level or target to filter on.
    /// Well-formed records are counted only if [`Filter::matches`] accepts
    /// them.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match try_parse(line) {
            Ok(record) if filter.matches(&record) => self.add_record(&record),
            Ok(_) => {}
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds every line of `text` that passes `filter` to the summary.
    ///
    /// See [`add_line_filtered`](Self::add_line_filtered) for how each line
    /// is counted.
    pub fn add_text_filtered(&mut self, text: impl AsRef<str>, filter: &Filter) {
        for line in text.as_ref().lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Reads lines from `reader` until the end and adds those that pass
    /// `filter` to the summary.
    ///
    /// The input is processed one line at a time, so large files need not
    /// fit in memory. Bytes that are not valid UTF-8 are replaced with
    /// `U+FFFD` before parsing rather than causing an error.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error have
    /// already been added to the summary.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Filter, Level, Summary};
    ///
    /// let input = b"t1 INFO http: ok\nt2 ERROR http: boom\nbad\n";
    /// let mut summary = Summary::new();
    /// summary.add_reader(&input[..], &Filter::new().with_min_level(Level::Warn))?;
    /// assert_eq!(summary.records(), 1);
    /// assert_eq!(summary.malformed(), 1);
    /// # Ok::<(), std::io::Error>(())
    /// ```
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

    /// Returns the level counts as a single-line JSON object.
    ///
    /// The object has the keys `total`, `malformed`, `trace`, `debug`,
    /// `info`, `warn` and `error`, in that order, with integer values. There
    /// is no trailing newline.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let summary = Summary::from_text("ts WARN db: slow\nbad\n");
    /// assert_eq!(
    ///     summary.to_json(),
    ///     r#"{"total":1,"malformed":1,"trace":0,"debug":0,"info":0,"warn":1,"error":0}"#
    /// );
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut json = format!(
            r#"{{"total":{},"malformed":{}"#,
            self.records(),
            self.malformed
        );
        for (level, count) in self.levels() {
            // Writing to a `String` cannot fail.
            let _ = write!(json, r#","{}":{count}"#, level_key(level));
        }
        json.push('}');
        json
    }
}

/// Returns the lowercase name of `level` used in reports.
fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}

impl fmt::Display for Summary {
    /// Formats the level counts as a plain-text report, one `key: count`
    /// line each for `total`, `malformed`, `trace`, `debug`, `info`, `warn`
    /// and `error`. Every line, including the last, ends with `\n`.
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let summary = Summary::from_text("ts WARN db: slow\nbad\n");
    /// assert_eq!(
    ///     summary.to_string(),
    ///     "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 0\n"
    /// );
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "total: {}", self.records())?;
        writeln!(f, "malformed: {}", self.malformed)?;
        for (level, count) in self.levels() {
            writeln!(f, "{}: {count}", level_key(level))?;
        }
        Ok(())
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
    fn filtered_lines_skip_non_matching_records() {
        let filter = Filter::new().with_min_level(Level::Warn).with_target_prefix("db");
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.count(Level::Error), 1);
        assert_eq!(summary.targets().collect::<Vec<_>>(), [("db", 2)]);
    }

    #[test]
    fn malformed_lines_are_counted_whatever_the_filter() {
        let filter = Filter::new().with_min_level(Level::Error).with_target_prefix("nothing");
        let mut summary = Summary::new();
        summary.add_text_filtered(SAMPLE, &filter);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 2);
    }

    #[test]
    fn blank_lines_are_ignored_when_filtering() {
        let mut summary = Summary::new();
        summary.add_text_filtered("\n  \n", &Filter::new().with_min_level(Level::Error));
        assert!(summary.is_empty());
    }

    #[test]
    fn add_reader_matches_add_text() {
        let filter = Filter::new().with_target_prefix("http");
        let mut from_reader = Summary::new();
        from_reader.add_reader(SAMPLE.as_bytes(), &filter).unwrap();
        let mut from_text = Summary::new();
        from_text.add_text_filtered(SAMPLE, &filter);
        assert_eq!(from_reader, from_text);
    }

    #[test]
    fn add_reader_handles_crlf_missing_final_newline_and_invalid_utf8() {
        let input: &[u8] = b"ts INFO a: x\r\nts INFO b: caf\xff\r\n\r\n\xfe\xfe\nts WARN a: end";
        let mut summary = Summary::new();
        summary.add_reader(input, &Filter::new()).unwrap();
        assert_eq!(summary.count(Level::Info), 2);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.target_count("a"), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn add_reader_reports_io_errors() {
        struct Failing;
        impl io::Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("disk on fire"))
            }
        }
        let mut summary = Summary::new();
        let err = summary
            .add_reader(io::BufReader::new(Failing), &Filter::new())
            .unwrap_err();
        assert_eq!(err.to_string(), "disk on fire");
    }

    #[test]
    fn text_report_format() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.to_string(),
            "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
        );
        assert_eq!(
            Summary::new().to_string(),
            "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
        );
    }

    #[test]
    fn json_report_format() {
        assert_eq!(
            Summary::from_text(SAMPLE).to_json(),
            r#"{"total":5,"malformed":2,"trace":0,"debug":1,"info":2,"warn":1,"error":1}"#
        );
        assert_eq!(
            Summary::new().to_json(),
            r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
        );
    }

    #[test]
    fn summary_is_thread_safe() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Summary>();
    }
}
