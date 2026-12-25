//! Summarize application log files.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// Log severity, least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Very detailed tracing.
    Trace,
    /// Diagnostic detail.
    Debug,
    /// Normal operation.
    Info,
    /// Something unexpected.
    Warn,
    /// A failure.
    Error,
}

impl Level {
    /// All levels, least severe first.
    pub const ALL: [Level; 5] = [Level::Trace, Level::Debug, Level::Info, Level::Warn, Level::Error];

    /// Lowercase name, as used in summaries.
    pub fn name(self) -> &'static str {
        match self {
            Level::Trace => "trace",
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

/// An unrecognized level name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLevelError(String);

impl fmt::Display for UnknownLevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown level {:?}", self.0)
    }
}

impl std::error::Error for UnknownLevelError {}

impl FromStr for Level {
    type Err = UnknownLevelError;

    /// Parses a level name, ignoring case.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Level::ALL
            .into_iter()
            .find(|l| l.name().eq_ignore_ascii_case(s))
            .ok_or_else(|| UnknownLevelError(s.to_string()))
    }
}

/// One parsed log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord<'a> {
    /// Timestamp token.
    pub timestamp: &'a str,
    /// Severity.
    pub level: Level,
    /// Component that logged the line.
    pub target: &'a str,
    /// Free text.
    pub message: &'a str,
}

/// Why a line is malformed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MalformedLine {
    /// A required field is missing.
    MissingField,
    /// The level is not one of the five uppercase names.
    BadLevel,
    /// The target is not followed by `: `.
    BadTarget,
}

impl fmt::Display for MalformedLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MalformedLine::MissingField => "missing field",
            MalformedLine::BadLevel => "unknown level",
            MalformedLine::BadTarget => "target must be followed by \": \"",
        })
    }
}

impl std::error::Error for MalformedLine {}

/// Parses one log line.
///
/// # Errors
///
/// Returns [`MalformedLine`] if the line does not match the log format.
pub fn parse_line(line: &str) -> Result<LogRecord<'_>, MalformedLine> {
    let mut parts = line.splitn(3, ' ');
    let timestamp = parts.next().filter(|t| !t.is_empty()).ok_or(MalformedLine::MissingField)?;
    let level_text = parts.next().ok_or(MalformedLine::MissingField)?;
    let rest = parts.next().ok_or(MalformedLine::MissingField)?;
    let level = Level::ALL
        .into_iter()
        .find(|l| l.name().to_ascii_uppercase() == level_text)
        .ok_or(MalformedLine::BadLevel)?;
    let (target, message) = rest.split_once(": ").or_else(|| rest.strip_suffix(':').map(|t| (t, ""))).ok_or(MalformedLine::BadTarget)?;
    if target.is_empty() || target.contains(' ') {
        return Err(MalformedLine::BadTarget);
    }
    Ok(LogRecord { timestamp, level, target, message })
}

/// Which records to count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only count records at least this severe.
    pub min_level: Option<Level>,
    /// Only count records whose target starts with this.
    pub target_prefix: Option<String>,
}

impl Filter {
    fn accepts(&self, record: &LogRecord<'_>) -> bool {
        self.min_level.is_none_or(|min| record.level >= min)
            && self.target_prefix.as_deref().is_none_or(|p| record.target.starts_with(p))
    }
}

/// Counts for one or more log files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    levels: [usize; 5],
    malformed: usize,
    targets: HashMap<String, usize>,
}

impl Summary {
    /// Summarizes the text of a log file.
    pub fn from_text(text: &str, filter: &Filter) -> Self {
        let mut summary = Self::default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match parse_line(line) {
                Ok(record) if filter.accepts(&record) => {
                    summary.levels[record.level as usize] += 1;
                    *summary.targets.entry(record.target.to_string()).or_insert(0) += 1;
                }
                Ok(_) => {}
                Err(_) => summary.malformed += 1,
            }
        }
        summary
    }

    /// Adds another summary's counts to this one.
    pub fn merge(&mut self, other: &Summary) {
        for (mine, theirs) in self.levels.iter_mut().zip(other.levels) {
            *mine += theirs;
        }
        self.malformed += other.malformed;
        for (target, n) in &other.targets {
            *self.targets.entry(target.clone()).or_insert(0) += n;
        }
    }

    /// Records counted.
    pub fn total(&self) -> usize {
        self.levels.iter().sum()
    }

    /// Records at `level`.
    pub fn count(&self, level: Level) -> usize {
        self.levels[level as usize]
    }

    /// Malformed lines.
    pub fn malformed(&self) -> usize {
        self.malformed
    }

    /// Records per target.
    pub fn targets(&self) -> &HashMap<String, usize> {
        &self.targets
    }

    /// The multi-line text report.
    pub fn to_text(&self) -> String {
        let mut out = format!("total: {}\nmalformed: {}\n", self.total(), self.malformed);
        for level in Level::ALL {
            out.push_str(&format!("{}: {}\n", level.name(), self.count(level)));
        }
        out
    }

    /// The single-line JSON report.
    pub fn to_json(&self) -> String {
        let levels: Vec<String> = Level::ALL.iter().map(|l| format!("\"{}\":{}", l.name(), self.count(*l))).collect();
        format!("{{\"total\":{},\"malformed\":{},{}}}", self.total(), self.malformed, levels.join(","))
    }
}
