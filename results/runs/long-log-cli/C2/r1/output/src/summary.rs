//! Aggregated statistics over log lines.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::io::{self, BufRead};

use crate::filter::Filter;
use crate::level::Level;
use crate::record::{LogRecord, parse_line};

/// Counts of log records by level and target, plus the number of malformed lines.
///
/// Build one from the text of a log file with [`Summary::from_text`], or feed
/// it line by line with [`Summary::add_line`]. Summaries of separate files can
/// be combined with [`Summary::merge`].
///
/// Blank lines (empty or whitespace-only) are ignored entirely: they are
/// neither records nor malformed. The `*_filtered` methods and
/// [`Summary::read_from`] take a [`Filter`]; records it rejects are not
/// counted, but malformed lines always are.
///
/// [`Display`](fmt::Display) renders the level counts as text, one
/// `key: value` per line; [`Summary::to_json`] renders them as JSON.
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
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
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

    /// Summarizes the text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines may end in `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds one line to the summary.
    ///
    /// The line is counted as a record if [`parse_line`] accepts it, as
    /// malformed otherwise, and is skipped if it is blank.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Adds one line to the summary if it is malformed or passes `filter`.
    ///
    /// Blank lines are skipped.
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

    /// Adds every line read from `reader` that is malformed or passes `filter`.
    ///
    /// Lines are processed one at a time, so the input does not have to fit
    /// in memory. Lines may end in `\n` or `\r\n`. Bytes that are not valid
    /// UTF-8 are replaced with U+FFFD rather than rejected.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error
    /// remain counted.
    pub fn read_from(&mut self, mut reader: impl BufRead, filter: &Filter) -> io::Result<()> {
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
    pub fn add_record(&mut self, record: &LogRecord) {
        self.levels[record.level() as usize] += 1;
        // Avoid allocating a key for targets that were already seen.
        if let Some(count) = self.targets.get_mut(record.target()) {
            *count += 1;
        } else {
            self.targets.insert(record.target().to_owned(), 1);
        }
    }

    /// Adds all counts of `other` to this summary.
    ///
    /// Merging the summaries of several files gives the same result as
    /// summarizing all of their lines together.
    pub fn merge(&mut self, other: Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_insert(0) += count;
        }
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the number of well-formed records, across all levels.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of malformed lines.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns the record count of every target seen, sorted by target name.
    #[must_use]
    pub fn targets(&self) -> impl ExactSizeIterator<Item = (&str, u64)> {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }

    /// Renders the counts as a single-line JSON object.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let summary = Summary::from_text("t WARN app: x\nbad\n");
    /// assert_eq!(
    ///     summary.to_json(),
    ///     r#"{"total":1,"malformed":1,"trace":0,"debug":0,"info":0,"warn":1,"error":0}"#
    /// );
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut json = String::from("{");
        for (i, (key, value)) in self.fields().enumerate() {
            let sep = if i == 0 { "" } else { "," };
            // Keys are fixed ASCII identifiers, so no escaping is needed.
            write!(json, "{sep}\"{key}\":{value}").expect("writing to a String cannot fail");
        }
        json.push('}');
        json
    }

    /// The reported fields in output order.
    fn fields(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [("total", self.records()), ("malformed", self.malformed)]
            .into_iter()
            .chain(Level::ALL.map(|level| (level_key(level), self.count(level))))
    }
}

/// Renders the counts as text, one `key: value` per line, without a trailing newline.
///
/// # Examples
///
/// ```
/// use logsum::Summary;
///
/// let summary = Summary::from_text("t WARN app: x\nbad\n");
/// assert_eq!(
///     summary.to_string(),
///     "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 0"
/// );
/// ```
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, (key, value)) in self.fields().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{key}: {value}")?;
        }
        Ok(())
    }
}

/// The lowercase output key for `level`.
const fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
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
2026-11-21T10:00:04Z DEBUG cache: miss
not a log line
2026-11-21T10:00:05Z FATAL app: unknown level
";

    fn level_counts(summary: &Summary) -> Vec<u64> {
        Level::ALL
            .iter()
            .map(|&level| summary.count(level))
            .collect()
    }

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert_eq!(level_counts(&summary), [0; 5]);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert_eq!(summary.targets().len(), 0);
        assert_eq!(summary.target_count("anything"), 0);
        assert_eq!(Summary::from_text(""), summary);
    }

    #[test]
    fn counts_records_per_level() {
        let summary = Summary::from_text(SAMPLE);
        // Trace, Debug, Info, Warn, Error
        assert_eq!(level_counts(&summary), [0, 1, 2, 1, 1]);
        assert_eq!(summary.records(), 5);
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_records_per_target_in_name_order() {
        let summary = Summary::from_text(SAMPLE);
        let targets: Vec<_> = summary.targets().collect();
        assert_eq!(targets, [("cache", 1), ("db.pool", 2), ("http.server", 2)]);
        assert_eq!(summary.target_count("db.pool"), 2);
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t FATAL app: x\nt INFO app:no-space\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.targets().len(), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let text = "\n\n   \n\t\r\nt INFO app: x\n\n \r\n";
        let summary = Summary::from_text(text);
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO app: x\r\nt WARN app: y");
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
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
        let mut a = Summary::from_text("t INFO web: a\nt ERROR db: b\nbad\n");
        let b = Summary::from_text("t INFO web: c\nt WARN cache: d\nalso bad\n");
        a.merge(b);
        assert_eq!(level_counts(&a), [0, 0, 2, 1, 1]);
        assert_eq!(a.malformed(), 2);
        let targets: Vec<_> = a.targets().collect();
        assert_eq!(targets, [("cache", 1), ("db", 1), ("web", 2)]);
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("2026-11-21T10:00:03Z").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_is_commutative_and_has_identity() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("t TRACE other: x\nbad\n");

        let mut ab = a.clone();
        ab.merge(b.clone());
        let mut ba = b;
        ba.merge(a.clone());
        assert_eq!(ab, ba);

        let mut with_empty = a.clone();
        with_empty.merge(Summary::new());
        assert_eq!(with_empty, a);
    }

    #[test]
    fn filtered_lines_skip_rejected_records_but_count_malformed() {
        let filter = Filter::new()
            .with_min_level(Level::Warn)
            .with_target_prefix("db");
        let mut summary = Summary::new();
        for line in SAMPLE.lines() {
            summary.add_line_filtered(line, &filter);
        }
        assert_eq!(level_counts(&summary), [0, 0, 0, 1, 1]);
        assert_eq!(summary.malformed(), 2);
        let targets: Vec<_> = summary.targets().collect();
        assert_eq!(targets, [("db.pool", 2)]);
    }

    #[test]
    fn read_from_matches_from_text() {
        let mut summary = Summary::new();
        summary
            .read_from(SAMPLE.as_bytes(), &Filter::default())
            .unwrap();
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn read_from_handles_crlf_blank_lines_and_missing_final_newline() {
        let input = "t INFO app: x\r\n\r\n  \nbad\r\nt WARN app: y";
        let mut summary = Summary::new();
        summary
            .read_from(input.as_bytes(), &Filter::default())
            .unwrap();
        assert_eq!(summary, Summary::from_text(input));
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn read_from_tolerates_invalid_utf8() {
        let input: &[u8] = b"t INFO app: caf\xE9\n\xFF\xFE\n";
        let mut summary = Summary::new();
        summary.read_from(input, &Filter::default()).unwrap();
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn read_from_reports_io_errors() {
        struct Failing;
        impl io::Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("disk on fire"))
            }
        }
        let mut summary = Summary::new();
        let err = summary
            .read_from(io::BufReader::new(Failing), &Filter::default())
            .unwrap_err();
        assert_eq!(err.to_string(), "disk on fire");
    }

    #[test]
    fn display_renders_text_report() {
        let expected = "\
total: 5
malformed: 2
trace: 0
debug: 1
info: 2
warn: 1
error: 1";
        assert_eq!(Summary::from_text(SAMPLE).to_string(), expected);
    }

    #[test]
    fn to_json_renders_single_line_object() {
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
    fn summary_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Summary>();
    }
}
