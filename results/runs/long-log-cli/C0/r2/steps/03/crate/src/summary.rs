//! Aggregate counts over many log lines.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead};

use crate::{Filter, Level, parse_line};

/// Counts gathered from one or more log files.
///
/// Build one with [`Summary::from_text`] (or [`Summary::add_text`] /
/// [`Summary::add_line`]), and combine summaries of several files with
/// [`Summary::merge`].
///
/// ```
/// use logsum::{Level, Summary};
///
/// let text = "\
/// 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
///
/// 2026-11-21T10:00:01Z WARN db: slow query
/// not a log line
/// ";
/// let summary = Summary::from_text(text);
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Warn), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Records per level, indexed by `Level as usize`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    targets: BTreeMap<String, u64>,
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
    ///
    /// `text` should consist of whole lines: a line split across two calls is
    /// counted as two separate lines.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Like [`Summary::add_text`], but only counts records accepted by `filter`.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Reads lines from `reader` until end of input, counting records accepted
    /// by `filter`.
    ///
    /// The input is processed one line at a time, so files of any size can be
    /// summarized. Lines may end in `\n` or `\r\n`. Bytes that are not valid
    /// UTF-8 are replaced with U+FFFD rather than causing an error.
    pub fn add_reader<R: BufRead>(&mut self, mut reader: R, filter: &Filter) -> io::Result<()> {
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

    /// Adds a single line (without its line terminator).
    ///
    /// Blank lines (empty or whitespace only) are ignored; lines that fail to
    /// parse are counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`Summary::add_line`], but only counts the record if `filter`
    /// accepts it. Malformed lines are counted regardless of the filter.
    pub fn add_line_filtered(&mut self, line: &str, filter: &Filter) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !filter.matches(&record) => {}
            Ok(record) => {
                self.levels[record.level as usize] += 1;
                // Avoid allocating a key for targets we have already seen.
                match self.targets.get_mut(record.target) {
                    Some(n) => *n += 1,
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
        for (target, &n) in &other.targets {
            match self.targets.get_mut(target) {
                Some(mine) => *mine += n,
                None => {
                    self.targets.insert(target.clone(), n);
                }
            }
        }
    }

    /// Number of well-formed records at `level`.
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Records per level, from least to most severe, including levels with a
    /// count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.count(level)))
    }

    /// Total number of well-formed records (malformed and blank lines excluded).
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

    /// Records per target, sorted by target name.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets.iter().map(|(t, &n)| (t.as_str(), n))
    }

    /// The counts as `key: value` lines (`total`, `malformed`, then each level
    /// in lowercase), each ending in a newline.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (key, n) in self.report_fields() {
            writeln!(out, "{key}: {n}").unwrap();
        }
        out
    }

    /// The same counts as [`Summary::to_text`], as a single-line JSON object
    /// (without a trailing newline).
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        for (i, (key, n)) in self.report_fields().into_iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            // Keys are fixed ASCII identifiers, so no escaping is needed.
            write!(out, "\"{key}\":{n}").unwrap();
        }
        out.push('}');
        out
    }

    fn report_fields(&self) -> Vec<(String, u64)> {
        let mut fields = vec![
            ("total".to_owned(), self.records()),
            ("malformed".to_owned(), self.malformed),
        ];
        fields.extend(
            self.levels()
                .map(|(level, n)| (level.as_str().to_ascii_lowercase(), n)),
        );
        fields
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
2026-11-21T10:00:05Z info http.server: lowercase level
";

    #[test]
    fn empty_summary_is_all_zero() {
        let s = Summary::new();
        assert_eq!(s.records(), 0);
        assert_eq!(s.malformed(), 0);
        assert!(s.levels().all(|(_, n)| n == 0));
        assert_eq!(s.targets().count(), 0);
        assert_eq!(Summary::from_text(""), s);
    }

    #[test]
    fn counts_levels() {
        let s = Summary::from_text(SAMPLE);
        assert_eq!(s.count(Level::Trace), 0);
        assert_eq!(s.count(Level::Debug), 1);
        assert_eq!(s.count(Level::Info), 2);
        assert_eq!(s.count(Level::Warn), 1);
        assert_eq!(s.count(Level::Error), 1);
        assert_eq!(s.records(), 5);
    }

    #[test]
    fn levels_iterates_in_severity_order_including_zeros() {
        let s = Summary::from_text(SAMPLE);
        let levels: Vec<_> = s.levels().collect();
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
    }

    #[test]
    fn counts_malformed_lines() {
        assert_eq!(Summary::from_text(SAMPLE).malformed(), 2);
    }

    #[test]
    fn counts_targets_of_well_formed_records_only() {
        let s = Summary::from_text(SAMPLE);
        let targets: Vec<_> = s.targets().collect();
        // Sorted by name; the malformed lowercase-level line is not counted.
        assert_eq!(targets, [("app::cache", 1), ("db", 2), ("http.server", 2)]);
        assert_eq!(s.target_count("db"), 2);
        assert_eq!(s.target_count("nope"), 0);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let s = Summary::from_text("\n\n   \n\t\n");
        assert_eq!(s, Summary::new());

        let s = Summary::from_text("\nts INFO a: x\n\n  \nts WARN a: y\n\n");
        assert_eq!(s.records(), 2);
        assert_eq!(s.malformed(), 0);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let s = Summary::from_text("ts INFO a: x\r\n\r\nts ERROR b: y");
        assert_eq!(s.count(Level::Info), 1);
        assert_eq!(s.count(Level::Error), 1);
        assert_eq!(s.malformed(), 0);
        assert_eq!(s.target_count("a"), 1);
        assert_eq!(s.target_count("b"), 1);
    }

    #[test]
    fn add_text_accumulates() {
        let mut s = Summary::new();
        s.add_text("ts INFO a: x\n");
        s.add_text("ts INFO a: y\nbad\n");
        assert_eq!(s.count(Level::Info), 2);
        assert_eq!(s.target_count("a"), 2);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn merge_adds_all_counts() {
        let mut a = Summary::from_text("ts INFO web: x\nts WARN db: y\nbad\n");
        let b = Summary::from_text("ts INFO web: z\nts ERROR auth: w\nworse\nworst\n");
        a.merge(&b);

        assert_eq!(a.count(Level::Info), 2);
        assert_eq!(a.count(Level::Warn), 1);
        assert_eq!(a.count(Level::Error), 1);
        assert_eq!(a.malformed(), 3);
        let targets: Vec<_> = a.targets().collect();
        assert_eq!(targets, [("auth", 1), ("db", 1), ("web", 2)]);
    }

    #[test]
    fn merge_equals_summarizing_concatenated_text() {
        let first = "ts INFO web: x\nbad\nts DEBUG db: q\n";
        let second = "\nts INFO web: z\nts TRACE db: r\n";

        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));

        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
    }

    #[test]
    fn filter_applies_to_records_but_not_malformed_lines() {
        let filter = Filter {
            min_level: Some(Level::Warn),
            target_prefix: Some("db".to_owned()),
        };
        let mut s = Summary::new();
        s.add_text_filtered(SAMPLE, &filter);
        assert_eq!(s.count(Level::Warn), 1);
        assert_eq!(s.count(Level::Error), 1);
        assert_eq!(s.records(), 2);
        assert_eq!(s.malformed(), 2);
        let targets: Vec<_> = s.targets().collect();
        assert_eq!(targets, [("db", 2)]);
    }

    #[test]
    fn add_reader_matches_add_text() {
        let filter = Filter {
            min_level: Some(Level::Info),
            ..Filter::default()
        };
        let mut from_reader = Summary::new();
        from_reader.add_reader(SAMPLE.as_bytes(), &filter).unwrap();
        let mut from_text = Summary::new();
        from_text.add_text_filtered(SAMPLE, &filter);
        assert_eq!(from_reader, from_text);
    }

    #[test]
    fn add_reader_handles_crlf_blank_lines_and_no_final_newline() {
        let mut s = Summary::new();
        s.add_reader(
            &b"ts INFO a: x\r\n\r\n  \nts WARN b: y"[..],
            &Filter::default(),
        )
        .unwrap();
        assert_eq!(s.count(Level::Info), 1);
        assert_eq!(s.count(Level::Warn), 1);
        assert_eq!(s.malformed(), 0);
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let mut s = Summary::new();
        s.add_reader(
            &b"ts ERROR a: bad \xff byte\n\xfe\xff\n"[..],
            &Filter::default(),
        )
        .unwrap();
        assert_eq!(s.count(Level::Error), 1);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn text_output_format() {
        let s = Summary::from_text(SAMPLE);
        assert_eq!(
            s.to_text(),
            "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
        );
    }

    #[test]
    fn json_output_format() {
        let s = Summary::from_text(SAMPLE);
        assert_eq!(
            s.to_json(),
            r#"{"total":5,"malformed":2,"trace":0,"debug":1,"info":2,"warn":1,"error":1}"#
        );
        assert_eq!(
            Summary::new().to_json(),
            r#"{"total":0,"malformed":0,"trace":0,"debug":0,"info":0,"warn":0,"error":0}"#
        );
    }

    #[test]
    fn merge_with_empty_is_identity_and_order_does_not_matter() {
        let a = Summary::from_text(SAMPLE);
        let b = Summary::from_text("ts WARN other: x\nbad\n");

        let mut with_empty = a.clone();
        with_empty.merge(&Summary::new());
        assert_eq!(with_empty, a);

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);
    }
}
