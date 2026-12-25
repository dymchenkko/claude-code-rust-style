//! Aggregation of parsed log lines into a [`Summary`].

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::parse::{Level, Record, parse_line};

/// Selects which well-formed records a [`Summary`] counts.
///
/// Malformed lines are never filtered: they are always counted.
/// The default filter accepts every record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only count records at this level or more severe.
    pub min_level: Option<Level>,
    /// Only count records whose target starts with this prefix.
    pub target_prefix: Option<String>,
}

impl Filter {
    /// Whether `record` passes the filter.
    pub fn matches(&self, record: &Record<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level >= min)
            && self
                .target_prefix
                .as_deref()
                .is_none_or(|prefix| record.target.starts_with(prefix))
    }
}

/// Counts of records per level and per target, plus the number of malformed
/// lines, accumulated over one or more log files.
///
/// ```
/// use logsum::{Level, Summary};
///
/// let mut a = Summary::from_text("t INFO web: ok\nt ERROR db: down\n");
/// let b = Summary::from_text("garbage\n\nt INFO web: ok\n");
/// a.merge(&b);
///
/// assert_eq!(a.records(), 3);
/// assert_eq!(a.level_count(Level::Info), 2);
/// assert_eq!(a.target_count("web"), 2);
/// assert_eq!(a.malformed(), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Indexed by `Level as usize`; `Level` variants are declared in order.
    levels: [u64; Level::ALL.len()],
    targets: BTreeMap<String, u64>,
    malformed: u64,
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
    pub fn add_text(&mut self, text: &str) {
        self.add_text_filtered(text, &Filter::default());
    }

    /// Like [`add_text`](Self::add_text), but only counts records that pass
    /// `filter`. Malformed lines are always counted.
    pub fn add_text_filtered(&mut self, text: &str, filter: &Filter) {
        for line in text.lines() {
            self.add_line_filtered(line, filter);
        }
    }

    /// Adds every line read from `reader`, streaming rather than loading
    /// it all into memory. Invalid UTF-8 is replaced with U+FFFD rather than
    /// treated as an error, so a corrupt byte only affects its own line.
    pub fn add_reader<R: BufRead>(&mut self, mut reader: R, filter: &Filter) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            // `parse_line` strips a trailing `\n` / `\r\n` itself; strip here too
            // so the blank-line check sees the bare content.
            let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            self.add_line_filtered(&String::from_utf8_lossy(line), filter);
        }
    }

    /// Adds a single line. Blank lines (empty or whitespace only) are ignored;
    /// lines that fail to parse are counted as malformed.
    pub fn add_line(&mut self, line: &str) {
        self.add_line_filtered(line, &Filter::default());
    }

    /// Like [`add_line`](Self::add_line), but a well-formed record is only
    /// counted if it passes `filter`. Malformed lines are always counted.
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

    /// Adds an already-parsed record.
    pub fn add_record(&mut self, record: &Record<'_>) {
        self.levels[record.level as usize] += 1;
        // Avoid allocating a key for targets we've already seen.
        if let Some(count) = self.targets.get_mut(record.target) {
            *count += 1;
        } else {
            self.targets.insert(record.target.to_owned(), 1);
        }
    }

    /// Adds all counts from `other` into `self`.
    pub fn merge(&mut self, other: &Summary) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        for (target, &count) in &other.targets {
            if let Some(mine) = self.targets.get_mut(target) {
                *mine += count;
            } else {
                self.targets.insert(target.clone(), count);
            }
        }
        self.malformed += other.malformed;
    }

    /// Total number of well-formed records.
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Number of records at exactly `level`.
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// `(level, count)` for every level, least severe first, including
    /// levels with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Number of records with the given target (0 if never seen).
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// `(target, count)` for every target seen, sorted by target name.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets.iter().map(|(t, &c)| (t.as_str(), c))
    }

    /// Number of non-blank lines that could not be parsed.
    pub fn malformed(&self) -> u64 {
        self.malformed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z WARN http.server: slow request
2026-11-21T10:00:02Z ERROR db: connection lost
this line is not a log record

2026-11-21T10:00:03Z INFO db: reconnected
2026-11-21T10:00:04Z info db: wrong case is malformed
";

    #[test]
    fn empty_summary_is_all_zero() {
        let s = Summary::new();
        assert_eq!(s.records(), 0);
        assert_eq!(s.malformed(), 0);
        assert!(s.levels().all(|(_, c)| c == 0));
        assert_eq!(s.targets().count(), 0);
        assert_eq!(Summary::from_text(""), s);
    }

    #[test]
    fn counts_levels_targets_and_malformed() {
        let s = Summary::from_text(LOG);
        assert_eq!(s.records(), 4);
        assert_eq!(s.malformed(), 2);
        assert_eq!(
            s.levels().collect::<Vec<_>>(),
            vec![
                (Level::Trace, 0),
                (Level::Debug, 0),
                (Level::Info, 2),
                (Level::Warn, 1),
                (Level::Error, 1),
            ]
        );
        assert_eq!(
            s.targets().collect::<Vec<_>>(),
            vec![("db", 2), ("http.server", 2)]
        );
        assert_eq!(s.target_count("db"), 2);
        assert_eq!(s.target_count("nope"), 0);
    }

    #[test]
    fn blank_lines_are_ignored_entirely() {
        let s = Summary::from_text("\n\n   \n\t\n\r\n");
        assert_eq!(s, Summary::new());

        let with_blanks = Summary::from_text("\nt INFO a: x\n\n  \nt INFO a: y\n\n");
        let without = Summary::from_text("t INFO a: x\nt INFO a: y\n");
        assert_eq!(with_blanks, without);
    }

    #[test]
    fn handles_crlf_and_missing_final_newline() {
        let lf = Summary::from_text("t INFO a: x\nt WARN b: y\n");
        assert_eq!(Summary::from_text("t INFO a: x\r\nt WARN b: y\r\n"), lf);
        assert_eq!(Summary::from_text("t INFO a: x\nt WARN b: y"), lf);
    }

    #[test]
    fn add_text_accumulates() {
        let mut s = Summary::new();
        s.add_text("t INFO a: x\n");
        s.add_text("t INFO a: y\nbad\n");
        assert_eq!(s.level_count(Level::Info), 2);
        assert_eq!(s.target_count("a"), 2);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn merge_adds_counts() {
        let mut a = Summary::from_text("t INFO web: x\nt ERROR db: y\nbad\n");
        let b = Summary::from_text("t INFO web: z\nt DEBUG cache: w\nbad\nbad\n");
        a.merge(&b);

        assert_eq!(a.records(), 4);
        assert_eq!(a.malformed(), 3);
        assert_eq!(a.level_count(Level::Info), 2);
        assert_eq!(a.level_count(Level::Debug), 1);
        assert_eq!(a.level_count(Level::Error), 1);
        assert_eq!(
            a.targets().collect::<Vec<_>>(),
            vec![("cache", 1), ("db", 1), ("web", 2)]
        );
    }

    #[test]
    fn merge_equals_summarizing_concatenation() {
        let first = "t INFO web: x\nbad\nt WARN db: y\n";
        let second = "\nt WARN web: z\nt TRACE q: w\n";
        let mut merged = Summary::from_text(first);
        merged.merge(&Summary::from_text(second));
        assert_eq!(merged, Summary::from_text(&format!("{first}{second}")));
    }

    fn filtered(text: &str, min_level: Option<Level>, prefix: Option<&str>) -> Summary {
        let filter = Filter {
            min_level,
            target_prefix: prefix.map(str::to_owned),
        };
        let mut s = Summary::new();
        s.add_text_filtered(text, &filter);
        s
    }

    #[test]
    fn default_filter_matches_everything() {
        let mut s = Summary::new();
        s.add_text_filtered(LOG, &Filter::default());
        assert_eq!(s, Summary::from_text(LOG));
    }

    #[test]
    fn min_level_filter_is_inclusive() {
        let s = filtered(LOG, Some(Level::Warn), None);
        assert_eq!(s.records(), 2);
        assert_eq!(s.level_count(Level::Info), 0);
        assert_eq!(s.level_count(Level::Warn), 1);
        assert_eq!(s.level_count(Level::Error), 1);
    }

    #[test]
    fn target_prefix_filter() {
        let s = filtered(LOG, None, Some("http"));
        assert_eq!(s.records(), 2);
        assert_eq!(s.targets().collect::<Vec<_>>(), vec![("http.server", 2)]);
        // Prefix is a plain string prefix and case-sensitive.
        assert_eq!(filtered(LOG, None, Some("HTTP")).records(), 0);
        assert_eq!(filtered(LOG, None, Some("")).records(), 4);
    }

    #[test]
    fn filters_combine() {
        let s = filtered(LOG, Some(Level::Warn), Some("db"));
        assert_eq!(s.records(), 1);
        assert_eq!(s.level_count(Level::Error), 1);
    }

    #[test]
    fn malformed_lines_are_counted_regardless_of_filter() {
        let s = filtered(LOG, Some(Level::Error), Some("nothing-matches"));
        assert_eq!(s.records(), 0);
        assert_eq!(s.malformed(), 2);
    }

    #[test]
    fn add_reader_matches_add_text() {
        let mut s = Summary::new();
        s.add_reader(LOG.as_bytes(), &Filter::default()).unwrap();
        assert_eq!(s, Summary::from_text(LOG));

        let mut crlf = Summary::new();
        crlf.add_reader(
            "t INFO a: x\r\n\r\nbad\r\nt WARN b: y".as_bytes(),
            &Filter::default(),
        )
        .unwrap();
        assert_eq!(crlf, Summary::from_text("t INFO a: x\nbad\nt WARN b: y\n"));
    }

    #[test]
    fn add_reader_tolerates_invalid_utf8() {
        let mut s = Summary::new();
        s.add_reader(
            &b"t INFO a: caf\xe9\n\xff\xfe\nt WARN b: y\n"[..],
            &Filter::default(),
        )
        .unwrap();
        assert_eq!(s.records(), 2);
        assert_eq!(s.malformed(), 1);
    }

    #[test]
    fn merge_is_commutative_and_has_identity() {
        let a = Summary::from_text("t INFO web: x\nbad\n");
        let b = Summary::from_text("t ERROR db: y\nt INFO web: z\n");

        let mut ab = a.clone();
        ab.merge(&b);
        let mut ba = b.clone();
        ba.merge(&a);
        assert_eq!(ab, ba);

        let mut a_empty = a.clone();
        a_empty.merge(&Summary::new());
        assert_eq!(a_empty, a);
    }
}
