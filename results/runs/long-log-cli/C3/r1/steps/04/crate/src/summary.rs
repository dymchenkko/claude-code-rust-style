//! Aggregation of log lines into a [`Summary`].

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::{Filter, Level, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// Feed a summary with [`add_text`](Self::add_text) (a whole file's contents)
/// or [`add_line`](Self::add_line) (one line at a time). Blank lines, i.e.
/// lines that are empty or contain only whitespace, are ignored entirely:
/// they count neither as records nor as malformed. Every other line either
/// parses as a record (see [`parse_line`]) or counts as malformed.
///
/// A summary created with [`with_filter`](Self::with_filter) only counts
/// records that pass its [`Filter`]; malformed lines are always counted.
///
/// Summaries of several files can be combined with [`merge`](Self::merge);
/// the result is the same as summarizing all of the files' lines at once,
/// provided both summaries use the same filter.
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let mut summary = Summary::from_text(
///     "t1 INFO http: served\n\
///      t2 ERROR db: connection lost\n\
///      \n\
///      garbage\n",
/// );
/// let other = Summary::from_text("t3 INFO http: served\n");
/// summary.merge(other);
///
/// assert_eq!(summary.count(Level::Info), 2);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 3);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("http"), 2);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts, indexed by position in [`Level::ALL`].
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    /// Kept sorted so that [`Summary::targets`] yields a stable order.
    targets: BTreeMap<String, u64>,
    filter: Filter,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty summary that only counts records passing `filter`.
    #[must_use]
    pub fn with_filter(filter: Filter) -> Self {
        Self {
            filter,
            ..Self::default()
        }
    }

    /// Creates a summary of `text`, the contents of a log file.
    ///
    /// Equivalent to [`Summary::new`] followed by [`add_text`](Self::add_text).
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines are split as by [`str::lines`], so both `\n` and `\r\n` line
    /// endings are accepted.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds every line read from `reader` to the summary.
    ///
    /// Lines are read one at a time, so arbitrarily large inputs can be
    /// summarized without loading them into memory. Lines are split like
    /// [`add_text`](Self::add_text) does; bytes that are not valid UTF-8 are
    /// replaced with U+FFFD rather than rejected.
    ///
    /// # Errors
    ///
    /// Returns any error from reading `reader`. Lines read before the error
    /// remain counted.
    pub fn add_reader(&mut self, mut reader: impl BufRead) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            self.add_line(&String::from_utf8_lossy(line));
        }
    }

    /// Adds a single line to the summary.
    ///
    /// Blank lines are ignored, lines that fail [`parse_line`] count as
    /// malformed, records rejected by the filter are ignored, and all others
    /// count towards their level and target.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Ok(record) = parse_line(line) else {
            self.malformed += 1;
            return;
        };
        if !self.filter.matches(&record) {
            return;
        }
        self.levels[record.level() as usize] += 1;
        // Look up by `&str` first so known targets don't allocate.
        if let Some(count) = self.targets.get_mut(record.target()) {
            *count += 1;
        } else {
            self.targets.insert(record.target().to_owned(), 1);
        }
    }

    /// Adds the counts of `other` to this summary.
    ///
    /// Counts are added as they are; this summary keeps its own filter.
    pub fn merge(&mut self, other: Summary) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_default() += count;
        }
    }

    /// Returns the number of records with the given `level`.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns `(level, count)` for every level, from least to most severe.
    ///
    /// Levels without records are included with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL.into_iter().zip(self.levels)
    }

    /// Returns the total number of well-formed records.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that failed to parse.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given `target`, or 0 if none.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` for every target seen, sorted by target.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets.iter().map(|(t, &c)| (t.as_str(), c))
    }
}
