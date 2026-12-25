//! Aggregation of many log lines into counts.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead};

use crate::filter::Filter;
use crate::level::Level;
use crate::record::parse_line;

/// Counts of records per level and per target, plus malformed lines.
///
/// Build a summary from the text of a log file with [`Summary::from_text`],
/// or feed it incrementally with [`add_text`](Self::add_text) and
/// [`add_line`](Self::add_line). Summaries of several files can be combined
/// with [`merge`](Self::merge).
///
/// Blank lines (empty or whitespace only) are ignored entirely: they are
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
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Indexed by `Level as usize`, which follows the order of [`Level::ALL`].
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

    /// Creates a summary of all lines in `text`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line in `text` to the summary.
    ///
    /// Lines may end in `\n` or `\r\n`; the last line need not be terminated.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line to the summary.
    ///
    /// The line may still carry its `\n` or `\r\n` terminator. Blank lines are
    /// ignored; lines that do not match the log format (see
    /// [`parse_line`](crate::parse_line)) are counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::new());
    }

    /// Adds a single line to the summary if it passes `filter`.
    ///
    /// Like [`add_line`](Self::add_line), but well-formed records rejected by
    /// `filter` are not counted at all. Malformed lines are always counted,
    /// whatever the filter.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.levels[record.level() as usize] += 1;
                // Avoid allocating a new key for targets we have already seen.
                if let Some(count) = self.targets.get_mut(record.target()) {
                    *count += 1;
                } else {
                    self.targets.insert(record.target().to_owned(), 1);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds every line read from `reader` that passes `filter`.
    ///
    /// Lines are read one at a time, so arbitrarily large inputs can be
    /// summarized in constant memory (apart from the per-target counts).
    /// Bytes that are not valid UTF-8 are replaced with `U+FFFD` before
    /// parsing rather than causing an error.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error
    /// remain counted.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Filter, Level, Summary};
    ///
    /// let input = b"t INFO a: x\nt ERROR a: y\nbad\n";
    /// let mut summary = Summary::new();
    /// summary.add_reader(&input[..], &Filter::new().min_level(Level::Warn))?;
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

    /// Adds all counts from `other` into this summary.
    ///
    /// Merging is commutative and associative, and merging an empty summary
    /// changes nothing, so per-file summaries can be combined in any order.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let mut total = Summary::from_text("t INFO a: x\n");
    /// total.merge(Summary::from_text("t WARN a: y\nbad\n"));
    /// assert_eq!(total.records(), 2);
    /// assert_eq!(total.malformed(), 1);
    /// assert_eq!(total.target_count("a"), 2);
    /// ```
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

    /// Returns the number of records per level, from least to most severe.
    ///
    /// Every level is included, even if its count is zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.count(level)))
    }

    /// Returns the total number of well-formed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that did not match the log format.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Formats the counts as the multi-line text report.
    ///
    /// One `name: count` line each for the total, malformed lines and every
    /// level from least to most severe; each line ends in `\n`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let summary = Summary::from_text("t WARN a: x\nbad\n");
    /// assert_eq!(
    ///     summary.to_text(),
    ///     "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 0\n",
    /// );
    /// ```
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = format!("total: {}\nmalformed: {}\n", self.records(), self.malformed);
        for (level, count) in self.levels() {
            // Writing to a `String` cannot fail.
            let _ = writeln!(out, "{}: {count}", level_key(level));
        }
        out
    }

    /// Formats the counts as a single-line JSON object, without a trailing
    /// newline.
    ///
    /// The keys are the same as in [`to_text`](Self::to_text), in the same
    /// order.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let summary = Summary::from_text("t WARN a: x\nbad\n");
    /// assert_eq!(
    ///     summary.to_json(),
    ///     r#"{"total":1,"malformed":1,"trace":0,"debug":0,"info":0,"warn":1,"error":0}"#,
    /// );
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = format!(
            "{{\"total\":{},\"malformed\":{}",
            self.records(),
            self.malformed
        );
        for (level, count) in self.levels() {
            // Writing to a `String` cannot fail.
            let _ = write!(out, ",\"{}\":{count}", level_key(level));
        }
        out.push('}');
        out
    }

    /// Returns the number of records per target, sorted by target name.
    ///
    /// Only targets that appeared in at least one record are included.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}

/// Returns the key used for `level` in reports.
fn level_key(level: Level) -> &'static str {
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
2026-11-21T10:00:02Z WARN db: slow query
2026-11-21T10:00:03Z ERROR db: connection lost
2026-11-21T10:00:04Z DEBUG app::cache: miss
garbage
2026-11-21T10:00:05Z info app: lowercase level
";

    #[test]
    fn empty_summary_is_all_zero() {
        let summary = Summary::new();
        assert_eq!(summary.records(), 0);
        assert_eq!(summary.malformed(), 0);
        assert!(summary.levels().all(|(_, n)| n == 0));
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
        assert_eq!(summary.malformed(), 2);
        assert_eq!(
            summary.targets().collect::<Vec<_>>(),
            [("app::cache", 1), ("db", 2), ("http.server", 2)]
        );
    }

    #[test]
    fn malformed_lines_do_not_count_towards_targets() {
        let summary = Summary::from_text("t info app: x\nt INFO app x\n");
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.target_count("app"), 0);
        assert_eq!(summary.targets().count(), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let summary = Summary::from_text("\n\n   \n\t\n\r\nt INFO a: x\n\n");
        assert_eq!(summary.records(), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let summary = Summary::from_text("t INFO a: x\r\nt WARN b: y");
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_line_accepts_terminated_lines() {
        let mut summary = Summary::new();
        summary.add_line("t ERROR a: x\n");
        summary.add_line("t ERROR a: x\r\n");
        summary.add_line("\n");
        assert_eq!(summary.count(Level::Error), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn incremental_matches_whole_text() {
        let mut summary = Summary::new();
        for line in SAMPLE.lines() {
            summary.add_line(line);
        }
        assert_eq!(summary, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_equals_summary_of_concatenation() {
        let (first, second) = SAMPLE.split_at(SAMPLE.find("2026-11-21T10:00:03Z").unwrap());
        let mut merged = Summary::from_text(first);
        merged.merge(Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(SAMPLE));
    }

    #[test]
    fn merge_combines_disjoint_and_shared_targets() {
        let mut a = Summary::from_text("t INFO x: 1\nt INFO shared: 2\nbad\n");
        let b = Summary::from_text("t TRACE y: 1\nt ERROR shared: 2\n");
        a.merge(b);
        assert_eq!(a.target_count("x"), 1);
        assert_eq!(a.target_count("y"), 1);
        assert_eq!(a.target_count("shared"), 2);
        assert_eq!(a.count(Level::Info), 2);
        assert_eq!(a.count(Level::Trace), 1);
        assert_eq!(a.count(Level::Error), 1);
        assert_eq!(a.malformed(), 1);
    }

    #[test]
    fn merge_is_commutative_and_has_identity() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("t WARN db: x\nnope\n");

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
    fn filter_drops_records_but_keeps_malformed() {
        let mut summary = Summary::new();
        let filter = Filter::new().min_level(Level::Warn).target_prefix("db");
        for line in SAMPLE.lines() {
            summary.add_line_filtered(line, &filter);
        }
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.count(Level::Error), 1);
        assert_eq!(summary.malformed(), 2);
        assert_eq!(summary.targets().collect::<Vec<_>>(), [("db", 2)]);
    }

    #[test]
    fn filter_still_ignores_blank_lines() {
        let mut summary = Summary::new();
        summary.add_line_filtered("   ", &Filter::new().target_prefix("x"));
        assert_eq!(summary, Summary::new());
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
    fn add_reader_handles_crlf_and_no_final_newline() {
        let mut summary = Summary::new();
        summary
            .add_reader(&b"t INFO a: x\r\n\r\nt WARN b: y"[..], &Filter::new())
            .unwrap();
        assert_eq!(summary.records(), 2);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let mut summary = Summary::new();
        summary
            .add_reader(&b"t INFO a: caf\xe9\n\xff\xfe\n"[..], &Filter::new())
            .unwrap();
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.malformed(), 1);
    }

    #[test]
    fn text_report_has_exact_format() {
        let summary = Summary::from_text(SAMPLE);
        assert_eq!(
            summary.to_text(),
            "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
        );
    }

    #[test]
    fn json_report_has_exact_format() {
        assert_eq!(
            Summary::new().to_json(),
            r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
        );
        assert_eq!(
            Summary::from_text(SAMPLE).to_json(),
            r#"{"total":5,"malformed":2,"trace":0,"debug":1,"info":2,"warn":1,"error":1}"#
        );
    }

    #[test]
    fn level_index_matches_all_order() {
        for (index, level) in Level::ALL.into_iter().enumerate() {
            assert_eq!(level as usize, index);
        }
    }
}
