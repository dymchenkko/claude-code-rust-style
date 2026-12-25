//! Aggregation of log records into counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::filter::Filter;
use crate::level::Level;
use crate::record::parse_line;

/// Counts of the records in one or more log files.
///
/// A summary is built by feeding it log text with [`Summary::add_text`] (or
/// [`Summary::from_text`]), and summaries of separate files can be combined
/// with [`Summary::merge`].
///
/// Blank lines (empty or containing only whitespace) are ignored entirely:
/// they are neither records nor malformed lines.
///
/// Records can be restricted with a [`Filter`] using the `*_filtered` methods
/// and [`Summary::add_reader`]. Malformed lines are always counted, whatever
/// the filter, since they cannot be matched against it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    level_counts: [u64; Level::ALL.len()],
    malformed: u64,
    target_counts: BTreeMap<String, u64>,
}

impl Summary {
    /// Returns an empty summary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a summary of the lines in `text`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let summary = Summary::from_text(
    ///     "2026-11-21T10:00:00Z INFO http.server: request served\n\
    ///      \n\
    ///      not a log line\n",
    /// );
    /// assert_eq!(summary.level_count(Level::Info), 1);
    /// assert_eq!(summary.malformed(), 1);
    /// assert_eq!(summary.target_count("http.server"), 1);
    /// ```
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

    /// Adds a single line (without its line terminator) to the summary.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Adds every line of `text` that passes `filter` to the summary.
    /// Malformed lines are counted regardless of the filter.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds a single line (without its line terminator) to the summary if it
    /// passes `filter`. Malformed lines are counted regardless of the filter.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        let record = match parse_line(line) {
            Ok(record) => record,
            Err(_) => {
                self.malformed += 1;
                return;
            }
        };
        if !filter.matches(&record) {
            return;
        }
        self.level_counts[record.level as usize] += 1;
        // Avoid allocating a new key when the target is already known.
        match self.target_counts.get_mut(record.target) {
            Some(count) => *count += 1,
            None => {
                self.target_counts.insert(record.target.to_owned(), 1);
            }
        }
    }

    /// Reads `reader` to the end and adds every line that passes `filter`.
    ///
    /// Lines are read one at a time, so the input does not have to fit in
    /// memory. Lines may end in `\n` or `\r\n`. Bytes that are not valid
    /// UTF-8 are replaced with U+FFFD rather than causing an error.
    ///
    /// # Errors
    ///
    /// Returns any error from reading `reader`. Lines read before the error
    /// have already been added.
    pub fn add_reader(&mut self, mut reader: impl BufRead, filter: &Filter) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            let mut line = buf.as_slice();
            if let Some(rest) = line.strip_suffix(b"\n") {
                line = rest.strip_suffix(b"\r").unwrap_or(rest);
            }
            self.add_line_filtered(&String::from_utf8_lossy(line), filter);
        }
    }

    /// Adds all of the counts in `other` to this summary.
    pub fn merge(&mut self, other: Summary) {
        for (count, other_count) in self.level_counts.iter_mut().zip(other.level_counts) {
            *count += other_count;
        }
        self.malformed += other.malformed;
        for (target, other_count) in other.target_counts {
            *self.target_counts.entry(target).or_default() += other_count;
        }
    }

    /// Returns the number of well-formed records at `level`.
    pub fn level_count(&self, level: Level) -> u64 {
        self.level_counts[level as usize]
    }

    /// Returns the number of well-formed records at each level, from least to
    /// most severe. Levels with no records are included with a count of zero.
    pub fn level_counts(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Returns the total number of well-formed records.
    pub fn records(&self) -> u64 {
        self.level_counts.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of well-formed records with the given target.
    pub fn target_count(&self, target: &str) -> u64 {
        self.target_counts.get(target).copied().unwrap_or(0)
    }

    /// Returns the number of records per target, sorted by target name. Only
    /// targets that appeared in at least one record are included.
    pub fn target_counts(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.target_counts
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }

    /// Formats the record and malformed-line counts as plain text, one
    /// `name: count` pair per line, ending with a newline.
    pub fn to_text(&self) -> String {
        self.report_fields()
            .map(|(name, count)| format!("{name}: {count}\n"))
            .collect()
    }

    /// Formats the record and malformed-line counts as a single-line JSON
    /// object, without a trailing newline.
    pub fn to_json(&self) -> String {
        let fields: Vec<String> = self
            .report_fields()
            .map(|(name, count)| format!("\"{name}\":{count}"))
            .collect();
        format!("{{{}}}", fields.join(","))
    }

    /// Returns the fields of a report, in output order.
    fn report_fields(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        let levels = self.level_counts().map(|(level, count)| {
            let name = match level {
                Level::Trace => "trace",
                Level::Debug => "debug",
                Level::Info => "info",
                Level::Warn => "warn",
                Level::Error => "error",
            };
            (name, count)
        });
        [("total", self.records()), ("malformed", self.malformed)]
            .into_iter()
            .chain(levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
2026-11-21T10:00:02Z ERROR app::db: connection lost
garbage
2026-11-21T10:00:03Z INFO app::db: reconnected
";

    #[test]
    fn empty_summary_has_no_counts() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert!(summary.level_counts().all(|(_, count)| count == 0));
        assert_eq!(summary.target_counts().count(), 0);
        assert_eq!(Summary::from_text(""), summary);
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
    fn counts_records_per_target_in_name_order() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("app::db", 2), ("http.server", 2)]
        );
        assert_eq!(summary.target_count("http.server"), 2);
        assert_eq!(summary.target_count("unknown"), 0);
    }

    #[test]
    fn counts_malformed_lines() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn malformed_lines_do_not_count_as_records() {
        let summary = Summary::from_text("t info x: m\nt INFO x:\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.target_counts().count(), 0);
    }

    #[test]
    fn ignores_blank_lines() {
        let summary = Summary::from_text("\n   \n\t\nt INFO x: m\n\n \r\n");
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO x: a\r\nt WARN x: b");
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_text_accumulates() {
        let mut summary = Summary::new();
        summary.add_text("t INFO x: a\n");
        summary.add_text("t INFO x: b\nbad\n");
        assert_eq!(summary.level_count(Level::Info), 2);
        assert_eq!(summary.target_count("x"), 2);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut merged = Summary::from_text("t INFO a: 1\nt WARN b: 2\nbad\n");
        merged.merge(Summary::from_text("t INFO b: 3\nt ERROR c: 4\nbad\n"));

        assert_eq!(merged.level_count(Level::Info), 2);
        assert_eq!(merged.level_count(Level::Warn), 1);
        assert_eq!(merged.level_count(Level::Error), 1);
        assert_eq!(merged.malformed(), 2);
        assert_eq!(
            merged.target_counts().collect::<Vec<_>>(),
            [("a", 1), ("b", 2), ("c", 1)]
        );
    }

    #[test]
    fn merge_matches_summarizing_concatenated_text() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("garbage").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn filtered_lines_are_not_counted_but_malformed_lines_are() {
        let filter = Filter {
            min_level: Level::Warn,
            target_prefix: "app".to_owned(),
        };
        let mut summary = Summary::new();
        summary.add_text_filtered(
            "t INFO app: low\n\
             t ERROR lib: other target\n\
             t ERROR app::db: kept\n\
             t WARN app: kept\n\
             garbage\n\
             \n",
            &filter,
        );
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.level_count(Level::Error), 1);
        assert_eq!(summary.level_count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 1);
        assert_eq!(
            summary.target_counts().collect::<Vec<_>>(),
            [("app", 1), ("app::db", 1)]
        );
    }

    #[test]
    fn add_reader_matches_add_text() {
        let mut summary = Summary::new();
        summary
            .add_reader(SAMPLE.as_bytes(), &Filter::default())
            .unwrap();
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn add_reader_handles_crlf_blank_lines_and_missing_final_newline() {
        let mut summary = Summary::new();
        summary
            .add_reader(
                &b"t INFO x: a\r\n\r\n  \nt WARN x: b"[..],
                &Filter::default(),
            )
            .unwrap();
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let mut summary = Summary::new();
        summary
            .add_reader(&b"t INFO x: caf\xe9\n\xff\xfe\n"[..], &Filter::default())
            .unwrap();
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn to_text_lists_counts_in_fixed_order() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.to_text(),
            "total: 4\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 2\nwarn: 1\n\
             error: 1\n"
        );
    }

    #[test]
    fn to_json_is_a_single_line_object() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.to_json(),
            r#"{"total":4,"malformed":1,"trace":0,"debug":0,"info":2,"warn":1,"error":1}"#
        );
        assert_eq!(
            Summary::new().to_json(),
            r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
        );
    }

    #[test]
    fn merge_with_empty_is_identity() {
        let mut summary = Summary::from_text(SAMPLE);
        summary.merge(Summary::new());
        assert_eq!(summary, Summary::from_text(SAMPLE));

        let mut empty = Summary::new();
        empty.merge(Summary::from_text(SAMPLE));
        assert_eq!(empty, Summary::from_text(SAMPLE));
    }
}
