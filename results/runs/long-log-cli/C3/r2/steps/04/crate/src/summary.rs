//! Aggregation of many log lines into counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead};

use crate::{Filter, Level, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// A summary is built by feeding it log text with [`add_text`](Self::add_text),
/// a stream with [`add_reader`](Self::add_reader), or individual lines with
/// [`add_line`](Self::add_line). Each non-blank line is parsed with
/// [`parse_line`]: well-formed lines that pass the summary's [`Filter`] count
/// towards their level and target, well-formed lines that don't are skipped,
/// and all other lines count as malformed, whatever the filter. Blank lines
/// (empty or only whitespace) are ignored entirely.
///
/// Summaries of separate inputs can be combined with [`merge`](Self::merge);
/// merging the summaries of two texts gives the same result as summarizing
/// their concatenation, provided both used the same filter.
///
/// Targets are kept in a sorted map, so [`targets`](Self::targets) yields
/// them in a stable, alphabetical order.
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let mut summary = Summary::from_text(
///     "t1 INFO http.server: request served in 12ms\n\
///      \n\
///      t2 ERROR db: connection lost\n\
///      garbage\n",
/// );
/// summary.merge(Summary::from_text("t3 INFO db: reconnected\n"));
///
/// assert_eq!(summary.count(Level::Info), 2);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 3);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db"), 2);
/// assert_eq!(
///     summary.targets().collect::<Vec<_>>(),
///     [("db", 2), ("http.server", 1)]
/// );
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts indexed by `Level as usize`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    targets: BTreeMap<String, u64>,
    filter: Filter,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty summary that only counts records matching `filter`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::{Filter, Level, Summary};
    ///
    /// let mut summary = Summary::with_filter(Filter::new().min_level(Level::Warn));
    /// summary.add_text("t INFO app: ok\nt ERROR app: failed\nbroken\n");
    /// assert_eq!(summary.records(), 1);
    /// assert_eq!(summary.malformed(), 1);
    /// ```
    #[must_use]
    pub fn with_filter(filter: Filter) -> Self {
        Self {
            filter,
            ..Self::default()
        }
    }

    /// Creates an unfiltered summary of all lines in `text`.
    ///
    /// Equivalent to calling [`add_text`](Self::add_text) on a new summary.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text` to the summary.
    ///
    /// Lines are split with [`str::lines`], so both `\n` and `\r\n` endings
    /// are accepted and a missing final newline is fine.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds every line read from `reader` to the summary.
    ///
    /// Lines are split like [`str::lines`] does. Input is processed line by
    /// line, so large files are not loaded into memory at once. Bytes that
    /// are not valid UTF-8 are replaced with `U+FFFD`; such a line still
    /// counts as a record if it otherwise matches the log format.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from `reader`. Lines read before the error
    /// remain counted.
    pub fn add_reader(&mut self, mut reader: impl BufRead) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                return Ok(());
            }
            let line = match buf.strip_suffix(b"\n") {
                Some(line) => line.strip_suffix(b"\r").unwrap_or(line),
                None => &buf,
            };
            self.add_line(&String::from_utf8_lossy(line));
        }
    }

    /// Adds a single line, without its line terminator, to the summary.
    ///
    /// Blank lines are ignored; lines that [`parse_line`] rejects count as
    /// malformed; records not matching the filter are skipped.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) if !self.filter.matches(&record) => {}
            Ok(record) => {
                self.levels[record.level() as usize] += 1;
                // Look up first so repeated targets don't allocate.
                if let Some(count) = self.targets.get_mut(record.target()) {
                    *count += 1;
                } else {
                    self.targets.insert(record.target().to_owned(), 1);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into this summary.
    ///
    /// Only counts are combined; this summary keeps its own filter. Takes
    /// `other` by value so its target names can be moved rather than copied.
    pub fn merge(&mut self, other: Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_insert(0) += count;
        }
    }

    /// Returns the number of well-formed records with the given `level`.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns `(level, count)` for every level, from least to most severe.
    ///
    /// Levels without records are included with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.count(level)))
    }

    /// Returns the total number of well-formed records that passed the filter.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that could not be parsed.
    #[must_use]
    pub const fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of well-formed records with the given `target`.
    ///
    /// Returns zero for targets that never appeared.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` for every target seen, sorted by target.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}
