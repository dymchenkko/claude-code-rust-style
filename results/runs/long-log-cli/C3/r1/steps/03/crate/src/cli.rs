//! Command-line interface of the `logsum` binary.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```
//!
//! # Options
//!
//! - `--min-level LEVEL` counts only records at `LEVEL` or more severe.
//!   `LEVEL` is matched case-insensitively, so `WARN` and `warn` both work.
//! - `--target PREFIX` counts only records whose target starts with `PREFIX`.
//! - `--json` prints the report as a single JSON object.
//! - `-h`, `--help` prints help and exits.
//!
//! Options take their value either as the next argument (`--target db`) or
//! inline (`--target=db`). If an option is repeated, the last one wins. An
//! argument of `--` ends option parsing; every later argument is a file.
//!
//! Malformed lines are always counted, whatever the filters.
//!
//! # Output
//!
//! ```text
//! total: 7
//! malformed: 1
//! trace: 0
//! debug: 1
//! info: 3
//! warn: 1
//! error: 2
//! ```
//!
//! With `--json`:
//!
//! ```text
//! {"total":7,"malformed":1,"trace":0,"debug":1,"info":3,"warn":1,"error":2}
//! ```
//!
//! `total` is the number of records that passed the filters; malformed
//! lines are not included in it.
//!
//! # Exit status
//!
//! - [`EXIT_SUCCESS`] (0): the report was printed.
//! - [`EXIT_FAILURE`] (1): a file could not be read, or the report could not
//!   be written. Nothing is printed to stdout if a file fails.
//! - [`EXIT_USAGE`] (2): bad usage; a short usage message is printed to stderr.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::{Filter, Level, Summary};

/// Exit status when the report was printed.
pub const EXIT_SUCCESS: u8 = 0;

/// Exit status when an input file could not be read or output failed.
pub const EXIT_FAILURE: u8 = 1;

/// Exit status for bad usage; 2 is the conventional value for Unix tools.
pub const EXIT_USAGE: u8 = 2;

/// One-line usage synopsis, printed on bad usage.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  count only records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    count only records whose target starts with PREFIX
  --json             print the report as a single JSON object
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.";

/// Runs `logsum` with `args`, excluding the program name, and returns the exit status.
///
/// The report goes to `stdout`; errors and usage messages go to `stderr`.
/// See the [module documentation](self) for the options, output format and
/// exit statuses.
///
/// # Examples
///
/// ```
/// let (mut out, mut err) = (Vec::new(), Vec::new());
/// let status = logsum::cli::run(["--bogus"], &mut out, &mut err);
/// assert_eq!(status, logsum::cli::EXIT_USAGE);
/// assert!(String::from_utf8(err)?.contains("unknown option `--bogus`"));
/// # Ok::<(), std::string::FromUtf8Error>(())
/// ```
pub fn run<I>(args: I, mut stdout: impl Write, mut stderr: impl Write) -> u8
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    // Failing to write to stderr leaves nothing sensible to do; the exit
    // status still reports the failure.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}\n\n{HELP}") {
                Ok(()) => EXIT_SUCCESS,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(e) => {
            _ = writeln!(stderr, "logsum: {e}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let summary = match summarize(&options) {
        Ok(summary) => summary,
        Err(e) => {
            _ = writeln!(stderr, "logsum: {e}");
            return EXIT_FAILURE;
        }
    };

    match write_report(&summary, options.format, &mut stdout).and_then(|()| stdout.flush()) {
        Ok(()) => EXIT_SUCCESS,
        Err(e) => {
            _ = writeln!(stderr, "logsum: cannot write output: {e}");
            EXIT_FAILURE
        }
    }
}

/// What the command line asks for.
#[derive(Debug)]
enum Command {
    Help,
    Summarize(Options),
}

#[derive(Debug)]
struct Options {
    files: Vec<PathBuf>,
    filter: Filter,
    format: Format,
}

#[derive(Debug, Clone, Copy)]
enum Format {
    Text,
    Json,
}

/// Why the command line could not be parsed.
#[derive(Debug)]
struct UsageError(String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let mut files = Vec::new();
    let mut filter = Filter::new();
    let mut format = Format::Text;

    while let Some(arg) = args.next() {
        // Non-UTF-8 arguments cannot be options, so they must be files.
        let Some(text) = arg.to_str() else {
            files.push(PathBuf::from(arg));
            continue;
        };
        if text == "--" {
            files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        // A lone `-` is treated as a file name, like any non-option.
        if text == "-" || !text.starts_with('-') {
            files.push(PathBuf::from(arg));
            continue;
        }

        let (name, inline) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (text, None),
        };
        match name {
            "-h" | "--help" | "--json" if inline.is_some() => {
                return Err(UsageError(format!("option `{name}` does not take a value")));
            }
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => format = Format::Json,
            "--min-level" => {
                let value = option_value(name, inline, &mut args)?;
                let Ok(level) = value.to_ascii_uppercase().parse::<Level>() else {
                    return Err(UsageError(format!(
                        "unknown level `{value}` for `--min-level`, \
                         expected TRACE, DEBUG, INFO, WARN or ERROR"
                    )));
                };
                filter = filter.min_level(level);
            }
            "--target" => {
                filter = filter.target_prefix(option_value(name, inline, &mut args)?);
            }
            _ => return Err(UsageError(format!("unknown option `{text}`"))),
        }
    }

    if files.is_empty() {
        return Err(UsageError("no input files".to_owned()));
    }
    Ok(Command::Summarize(Options {
        files,
        filter,
        format,
    }))
}

/// Returns the value of option `name`: `inline` if given as `--name=value`,
/// otherwise the next argument.
fn option_value(
    name: &str,
    inline: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    args.next()
        .ok_or_else(|| UsageError(format!("option `{name}` requires a value")))?
        .into_string()
        .map_err(|raw| {
            UsageError(format!(
                "value of `{name}` is not valid UTF-8: `{}`",
                raw.display()
            ))
        })
}

/// A file that could not be opened or read.
#[derive(Debug)]
struct FileError {
    path: PathBuf,
    source: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

fn summarize(options: &Options) -> Result<Summary, FileError> {
    let mut summary = Summary::with_filter(options.filter.clone());
    for path in &options.files {
        File::open(path)
            .and_then(|file| summary.add_reader(BufReader::new(file)))
            .map_err(|source| FileError {
                path: path.clone(),
                source,
            })?;
    }
    Ok(summary)
}

fn write_report(summary: &Summary, format: Format, out: &mut impl Write) -> io::Result<()> {
    let total = summary.records();
    let malformed = summary.malformed();
    match format {
        Format::Text => {
            writeln!(out, "total: {total}")?;
            writeln!(out, "malformed: {malformed}")?;
            for (level, count) in summary.levels() {
                writeln!(out, "{}: {count}", level_key(level))?;
            }
        }
        Format::Json => {
            // All values are integers and all keys fixed ASCII, so no escaping is needed.
            write!(out, r#"{{"total":{total},"malformed":{malformed}"#)?;
            for (level, count) in summary.levels() {
                write!(out, r#","{}":{count}"#, level_key(level))?;
            }
            writeln!(out, "}}")?;
        }
    }
    Ok(())
}

/// Returns the lowercase key used for `level` in the report.
fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}
