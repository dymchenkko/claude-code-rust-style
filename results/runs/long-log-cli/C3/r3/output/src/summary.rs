//! Aggregation of many log lines into per-level and per-target counts.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

use crate::{Filter, Level, Record, parse_line};

/// Counts of records per level and per target, plus malformed lines.
///
/// Feed it whole files with [`add_text`](Self::add_text) or single lines with
/// [`add_line`](Self::add_line). Blank lines (empty or whitespace only) are
/// ignored entirely: they count neither as records nor as malformed. Every
/// other line is either counted as a record (under its level and target) or
/// as malformed.
///
/// A summary created with [`with_filter`](Self::with_filter) only counts
/// records that pass the [`Filter`]. Malformed lines are always counted,
/// whatever the filter.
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

    /// Returns the filter records must pass to be counted.
    #[must_use]
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Adds every line of `text`, e.g. the full contents of a log file.
    ///
    /// Lines may end in `\n` or `\r\n`; a missing final newline is fine.
    pub fn add_text(&mut self, text: &str) {
        for line in text.lines() {
            self.add_line(line);
        }
    }

    /// Adds every line read from `reader`, one line at a time.
    ///
    /// Unlike [`add_text`](Self::add_text), the input need not fit in memory
    /// or be valid UTF-8: invalid byte sequences are replaced with `U+FFFD`
    /// before parsing, so they end up in the message or make the line malformed.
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
            self.add_line(&String::from_utf8_lossy(&buf));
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

    /// Adds an already parsed record, if it passes the summary's filter.
    pub fn add_record(&mut self, record: &Record<'_>) {
        if !self.filter.matches(record) {
            return;
        }
        self.levels[record.level.index()] += 1;
        // Look up by `&str` first so known targets don't allocate.
        if let Some(count) = self.targets.get_mut(record.target) {
            *count += 1;
        } else {
            self.targets.insert(record.target.to_owned(), 1);
        }
    }

    /// Adds all counts from `other` into `self`.
    ///
    /// Counts are added as they are; `other`'s filter is not re-applied and
    /// `self` keeps its own filter. Merge summaries built with the same filter
    /// to get meaningful totals.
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

    /// Returns the total number of counted records, across all levels.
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

    /// Writes the level counts as `key: value` lines.
    ///
    /// The keys are, in order, `total` (counted records), `malformed`, and
    /// one per level from `trace` to `error`.
    ///
    /// # Errors
    ///
    /// Returns any error from writing to `out`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let mut summary = Summary::new();
    /// summary.add_text("t INFO app: hi\noops\n");
    ///
    /// let mut out = Vec::new();
    /// summary.write_text(&mut out)?;
    /// assert_eq!(
    ///     String::from_utf8(out).unwrap(),
    ///     "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 1\nwarn: 0\nerror: 0\n",
    /// );
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn write_text(&self, mut out: impl Write) -> io::Result<()> {
        for (key, value) in self.report_fields() {
            writeln!(out, "{key}: {value}")?;
        }
        Ok(())
    }

    /// Writes the same counts as [`write_text`](Self::write_text) as one JSON object line.
    ///
    /// # Errors
    ///
    /// Returns any error from writing to `out`.
    ///
    /// # Examples
    ///
    /// ```
    /// use logsum::Summary;
    ///
    /// let mut out = Vec::new();
    /// Summary::new().write_json(&mut out)?;
    /// assert_eq!(
    ///     String::from_utf8(out).unwrap(),
    ///     "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n",
    /// );
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn write_json(&self, mut out: impl Write) -> io::Result<()> {
        // Keys are fixed ASCII identifiers and values are integers, so no
        // JSON escaping is needed.
        out.write_all(b"{")?;
        for (i, (key, value)) in self.report_fields().enumerate() {
            let sep = if i == 0 { "" } else { "," };
            write!(out, "{sep}\"{key}\":{value}")?;
        }
        out.write_all(b"}\n")
    }

    /// The report keys and values, in output order.
    fn report_fields(&self) -> impl Iterator<Item = (&'static str, u64)> {
        let levels = Level::ALL.map(|level| (level_key(level), self.count(level)));
        [("total", self.records()), ("malformed", self.malformed)]
            .into_iter()
            .chain(levels)
    }
}

/// The lowercase report key for `level`, e.g. `"warn"`.
const fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}
