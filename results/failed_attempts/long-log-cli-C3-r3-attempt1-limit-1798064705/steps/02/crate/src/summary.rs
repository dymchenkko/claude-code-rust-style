//! Aggregation of many log lines into a [`Summary`].

use std::collections::BTreeMap;

use crate::{Level, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// Build one from the text of a log file with [`Summary::from_text`], or feed
/// lines incrementally with [`add_text`](Summary::add_text) and
/// [`add_line`](Summary::add_line). Blank lines (empty or whitespace-only) are
/// ignored entirely: they count neither as records nor as malformed.
///
/// Summaries of separate files can be combined with [`merge`](Summary::merge);
/// merging gives the same result as summarizing the concatenated lines.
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
/// let mut summary = Summary::from_text(text);
/// assert_eq!(summary.count(Level::Info), 1);
/// assert_eq!(summary.count(Level::Error), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("db.pool"), 1);
///
/// summary.merge(Summary::from_text("2026-11-21T11:00:00Z WARN db.pool: slow query\n"));
/// assert_eq!(summary.records(), 3);
/// assert_eq!(summary.target_count("db.pool"), 2);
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

    /// Summarizes the full text of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut summary = Self::new();
        summary.add_text(text);
        summary
    }

    /// Adds every line of `text`, which may end in `\n` or `\r\n`.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds a single line, given without its line terminator.
    ///
    /// Blank lines are ignored; lines that [`parse_line`] rejects count as malformed.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => {
                self.levels[record.level as usize] += 1;
                // Avoid allocating a key for targets we've already seen.
                if let Some(count) = self.targets.get_mut(record.target) {
                    *count += 1;
                } else {
                    self.targets.insert(record.target.to_owned(), 1);
                }
            }
            Err(_) => self.malformed += 1,
        }
    }

    /// Adds all counts from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        for (total, count) in self.levels.iter_mut().zip(other.levels) {
            *total += count;
        }
        self.malformed += other.malformed;
        for (target, count) in other.targets {
            *self.targets.entry(target).or_default() += count;
        }
    }

    /// Returns the number of records at `level`.
    #[must_use]
    pub const fn count(&self, level: Level) -> u64 {
        self.levels[level as usize]
    }

    /// Returns the total number of well-formed records, across all levels.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that were not valid log records.
    #[must_use]
    pub const fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of records with the given target, or 0 if none.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Iterates over `(target, record count)` pairs, sorted by target name.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}
