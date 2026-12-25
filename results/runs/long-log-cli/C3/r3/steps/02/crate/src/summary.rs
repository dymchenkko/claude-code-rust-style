//! Aggregation of many log lines into per-level and per-target counts.

use std::collections::BTreeMap;

use crate::{Level, Record, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// Feed it whole files with [`add_text`](Self::add_text) or single lines with
/// [`add_line`](Self::add_line). Blank lines (empty or whitespace only) are
/// ignored entirely: they count neither as records nor as malformed. Every
/// other line is either counted as a record (under its level and target) or
/// as malformed.
///
/// Summaries of separate files can be combined with [`merge`](Self::merge);
/// the result is the same as summarizing the files' lines together.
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
/// not a log line
/// ";
/// let mut summary = Summary::new();
/// summary.add_text(text);
///
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.records(), 2);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Record counts, indexed by [`Level::index`].
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    /// Sorted by target name so iteration order is stable for reports.
    targets: BTreeMap<String, u64>,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds every line of `text`, e.g. the full contents of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`; a missing final newline is fine.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line, counting it as a record or as malformed.
    ///
    /// Blank lines (empty or whitespace only) are ignored.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => self.add_record(&record),
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds an already parsed record.
    pub fn add_record(&mut self, record: &Record<'_>) {
        self.levels[record.level.index()] += 1;
        // Look up by `&str` first so known targets don't allocate.
        if let Some(count) = self.targets.get_mut(record.target) {
            *count += 1;
        } else {
            self.targets.insert(record.target.to_owned(), 1);
        }
    }

    /// Adds all counts from `other` into `self`.
    pub fn merge(&mut self, other: &Self) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, &count) in &other.targets {
            if let Some(mine) = self.targets.get_mut(target) {
                *mine += count;
            } else {
                self.targets.insert(target.clone(), count);
            }
        }
    }

    /// Returns the number of records with the given level.
    #[must_use]
    pub fn count(&self, level: Level) -> u64 {
        self.levels[level.index()]
    }

    /// Returns the total number of well-formed records, across all levels.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that failed to parse.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, `0` if none.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Iterates over `(target, count)` pairs, sorted by target name.
    #[must_use]
    pub fn targets(&self) -> impl ExactSizeIterator<Item = (&str, u64)> {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}
