//! Command-line argument parsing for the `logsum` binary.
//!
//! The accepted syntax is [`USAGE`]:
//!
//! - `--min-level LEVEL` only counts records at `LEVEL` or more severe; `LEVEL`
//!   is case-insensitive (`WARN`, `warn`).
//! - `--target PREFIX` only counts records whose target starts with `PREFIX`.
//! - `--json` selects JSON output instead of `key: value` lines.
//!
//! Flags may appear anywhere among the files, and values may also be attached
//! as `--min-level=warn`. If a flag is given more than once, the last one wins.
//! Everything after `--` is treated as a file, even if it starts with `-`.
//!
//! # Examples
//!
//! ```
//! use logsum::Level;
//! use logsum::cli::Args;
//!
//! let args = Args::parse(["--min-level", "warn", "app.log"].map(Into::into))?;
//! assert_eq!(args.filter.min_level(), Level::Warn);
//! assert_eq!(args.files, ["app.log"].map(std::path::PathBuf::from));
//! # Ok::<(), logsum::cli::UsageError>(())
//! ```

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::{Filter, Level, ParseLevelError};

/// One-line usage synopsis, printed alongside usage errors.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Parsed command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of `key: value` lines.
    pub json: bool,
    /// The log files to summarize, in the order given; never empty.
    pub files: Vec<PathBuf>,
}

impl Args {
    /// Parses arguments, excluding the program name (i.e. `std::env::args_os().skip(1)`).
    ///
    /// # Errors
    ///
    /// Returns a [`UsageError`] if no files are given, a flag is unknown or
    /// missing its value, a flag value is not valid UTF-8, or the level is unknown.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let mut filter = Filter::new();
        let mut json = false;
        let mut files = Vec::new();

        while let Some(arg) = args.next() {
            if !is_flag(&arg) {
                files.push(arg.into());
                continue;
            }
            let Some(arg) = arg.to_str() else {
                return Err(UsageError::new(Kind::UnknownFlag(
                    arg.to_string_lossy().into_owned(),
                )));
            };
            let (name, inline_value) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (arg, None),
            };
            match name {
                "--" if inline_value.is_none() => {
                    files.extend(args.by_ref().map(PathBuf::from));
                }
                "--json" if inline_value.is_none() => json = true,
                "--min-level" => {
                    let value = flag_value("--min-level", inline_value, &mut args)?;
                    let level = value.parse::<Level>().map_err(Kind::InvalidLevel)?;
                    filter = filter.with_min_level(level);
                }
                "--target" => {
                    let value = flag_value("--target", inline_value, &mut args)?;
                    filter = filter.with_target_prefix(value);
                }
                _ => return Err(UsageError::new(Kind::UnknownFlag(arg.to_owned()))),
            }
        }

        if files.is_empty() {
            return Err(UsageError::new(Kind::NoFiles));
        }
        Ok(Self {
            filter,
            json,
            files,
        })
    }
}

/// Returns `true` for arguments that look like flags; a lone `-` is a file.
fn is_flag(arg: &OsString) -> bool {
    let bytes = arg.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// Takes a flag's value, either attached (`--flag=value`) or as the next argument.
fn flag_value(
    flag: &'static str,
    inline: Option<String>,
    rest: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline {
        return Ok(value);
    }
    let value = rest.next().ok_or(Kind::MissingValue(flag))?;
    value
        .into_string()
        .map_err(|_not_utf8| UsageError::new(Kind::NotUtf8(flag)))
}

/// Invalid command-line usage; the program should print [`USAGE`] and exit with code 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    NoFiles,
    UnknownFlag(String),
    MissingValue(&'static str),
    NotUtf8(&'static str),
    InvalidLevel(ParseLevelError),
}

impl UsageError {
    const fn new(kind: Kind) -> Self {
        Self { kind }
    }
}

impl From<Kind> for UsageError {
    fn from(kind: Kind) -> Self {
        Self::new(kind)
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Kind::NoFiles => f.write_str("no input files"),
            Kind::UnknownFlag(flag) => write!(f, "unknown flag `{flag}`"),
            Kind::MissingValue(flag) => write!(f, "`{flag}` needs a value"),
            Kind::NotUtf8(flag) => write!(f, "value for `{flag}` is not valid UTF-8"),
            Kind::InvalidLevel(err) => err.fmt(f),
        }
    }
}

impl Error for UsageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            Kind::InvalidLevel(err) => Some(err),
            _ => None,
        }
    }
}
