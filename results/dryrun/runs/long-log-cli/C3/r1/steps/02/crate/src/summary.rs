use std::collections::BTreeMap;

use crate::level::Level;
use crate::record::parse_line;

/// Counts of records per level and per target, plus malformed lines.
///
/// Feed log text with [`add_text`](Summary::add_text) or individual lines
/// with [`add_line`](Summary::add_line). Each line is parsed with
/// [`parse_line`]: well-formed lines are counted under their level and
/// target, lines that fail to parse are counted as malformed, and blank
/// lines (empty or whitespace only) are ignored entirely.
///
/// Summaries of separate inputs can be combined with
/// [`merge`](Summary::merge); merging the summaries of two texts gives the
/// same result as summarizing the texts one after the other.
///
/// # Examples
///
/// ```
/// use logsum::{Level, Summary};
///
/// let mut summary = Summary::new();
/// summary.add_text("\
/// 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
/// 2026-11-21T10:00:01Z WARN http.server: slow request
///
/// not a log line
/// 2026-11-21T10:00:02Z INFO db: query ok
/// ");
///
/// assert_eq!(summary.level_count(Level::Info), 2);
/// assert_eq!(summary.level_count(Level::Warn), 1);
/// assert_eq!(summary.malformed(), 1);
/// assert_eq!(summary.target_count("http.server"), 2);
/// assert_eq!(summary.records(), 3);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Indexed by `level_index`.
    levels: [u64; Level::ALL.len()],
    malformed: u64,
    /// Sorted so iteration order is stable for reporting.
    targets: BTreeMap<String, u64>,
}

impl Summary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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

    /// Adds a single line to the summary.
    ///
    /// Blank lines are ignored, lines that [`parse_line`] rejects count as
    /// malformed, and all other lines count towards their level and target.
    pub fn add_line(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        match parse_line(line) {
            Ok(record) => {
                self.levels[level_index(record.level())] += 1;
                // Look up before inserting so the target is only allocated
                // the first time it is seen.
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
    /// # Examples
    ///
    /// ```
    /// use logsum::{Level, Summary};
    ///
    /// let mut first = Summary::new();
    /// first.add_text("ts ERROR db: down\n");
    /// let mut second = Summary::new();
    /// second.add_text("ts ERROR db: still down\ngarbage\n");
    ///
    /// first.merge(second);
    /// assert_eq!(first.level_count(Level::Error), 2);
    /// assert_eq!(first.target_count("db"), 2);
    /// assert_eq!(first.malformed(), 1);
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

    /// Returns the number of well-formed records with the given level.
    #[must_use]
    pub fn level_count(&self, level: Level) -> u64 {
        self.levels[level_index(level)]
    }

    /// Returns `(level, count)` pairs for all levels, least severe first.
    ///
    /// Levels without records are included with a count of zero.
    pub fn levels(&self) -> impl Iterator<Item = (Level, u64)> + '_ {
        Level::ALL
            .into_iter()
            .map(|level| (level, self.level_count(level)))
    }

    /// Returns the number of well-formed records across all levels.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.levels.iter().sum()
    }

    /// Returns the number of non-blank lines that failed to parse.
    #[must_use]
    pub fn malformed(&self) -> u64 {
        self.malformed
    }

    /// Returns the number of well-formed records with the given target.
    ///
    /// Targets are matched exactly, without the trailing `:`.
    #[must_use]
    pub fn target_count(&self, target: &str) -> u64 {
        self.targets.get(target).copied().unwrap_or(0)
    }

    /// Returns `(target, count)` pairs for every target seen, sorted by target.
    pub fn targets(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        self.targets
            .iter()
            .map(|(target, &count)| (target.as_str(), count))
    }
}

/// Position of `level` in [`Level::ALL`] and in `Summary::levels`.
fn level_index(level: Level) -> usize {
    level as usize
}
