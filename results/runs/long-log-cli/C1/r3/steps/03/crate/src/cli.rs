//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`], which keeps everything here
//! testable without spawning processes.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// The usage synopsis printed for `--help` and after usage errors.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Exit code for success.
pub const EXIT_OK: u8 = 0;
/// Exit code when a file cannot be read.
pub const EXIT_IO_ERROR: u8 = 1;
/// Exit code for bad usage.
pub const EXIT_USAGE: u8 = 2;

/// What the command line asks the tool to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print the usage synopsis and exit successfully.
    Help,
    /// Summarize files.
    Summarize(Options),
}

/// Options for summarizing files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of plain text.
    pub json: bool,
    /// The files to summarize, in order. Never empty.
    pub files: Vec<PathBuf>,
}

/// A problem with the command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageError(String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parses command-line arguments, excluding the program name.
///
/// Flags and files may appear in any order. Flag values may be given as a
/// separate argument (`--target db`) or after `=` (`--target=db`). If a flag
/// is repeated, the last value wins. `--` ends flag parsing, so later
/// arguments are always files.
///
/// # Errors
///
/// Returns a [`UsageError`] for unknown flags, flags missing their value,
/// unknown levels, or when no files are given.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let mut filter = Filter::default();
    let mut json = false;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str() else {
            // Not valid UTF-8, so it cannot be a flag.
            files.push(PathBuf::from(arg));
            continue;
        };
        if text == "--" {
            files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        if !text.starts_with('-') || text == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        let mut value = || -> Result<String, UsageError> {
            match inline_value.clone() {
                Some(value) => Ok(value),
                None => args
                    .next()
                    .ok_or_else(|| UsageError(format!("{name} requires a value")))?
                    .into_string()
                    .map_err(|_| UsageError(format!("value for {name} is not valid UTF-8"))),
            }
        };
        match name {
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--json" if inline_value.is_none() => json = true,
            "--min-level" => filter.min_level = Some(parse_level(&value()?)?),
            "--target" => filter.target_prefix = Some(value()?),
            _ => return Err(UsageError(format!("unknown option {text}"))),
        }
    }

    if files.is_empty() {
        return Err(UsageError("no files given".to_owned()));
    }
    Ok(Command::Summarize(Options {
        filter,
        json,
        files,
    }))
}

/// Parses a level name case-insensitively.
fn parse_level(name: &str) -> Result<Level, UsageError> {
    name.to_ascii_uppercase().parse().map_err(|_| {
        UsageError(format!(
            "unknown level {name:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        ))
    })
}

/// Formats a summary as the plain-text report, one `name: count` per line.
pub fn render_text(summary: &Summary) -> String {
    let mut out = format!(
        "total: {}\nmalformed: {}\n",
        summary.total_records(),
        summary.malformed()
    );
    for (level, count) in summary.level_counts() {
        out.push_str(&format!("{}: {count}\n", level_key(level)));
    }
    out
}

/// Formats a summary as a single-line JSON object, without a trailing
/// newline.
pub fn render_json(summary: &Summary) -> String {
    let mut out = format!(
        "{{\"total\":{},\"malformed\":{}",
        summary.total_records(),
        summary.malformed()
    );
    for (level, count) in summary.level_counts() {
        out.push_str(&format!(",\"{}\":{count}", level_key(level)));
    }
    out.push('}');
    out
}

/// The lowercase name a level is reported under.
fn level_key(level: Level) -> String {
    level.as_str().to_ascii_lowercase()
}

/// Summarizes the given files into one summary.
///
/// # Errors
///
/// Returns the path and error of the first file that cannot be read.
pub fn summarize_files(
    files: &[PathBuf],
    filter: &Filter,
) -> Result<Summary, (PathBuf, io::Error)> {
    let mut total = Summary::new();
    for path in files {
        total.merge(summarize_file(path, filter).map_err(|err| (path.clone(), err))?);
    }
    Ok(total)
}

fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader_filtered(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

/// Runs the tool with the given arguments (excluding the program name),
/// writing the report to `stdout` and diagnostics to `stderr`.
///
/// Returns the process exit code: [`EXIT_OK`], [`EXIT_IO_ERROR`] if a file
/// cannot be read (nothing is printed to `stdout` in that case), or
/// [`EXIT_USAGE`] for bad usage.
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    // Failures to write diagnostics are ignored: there is nowhere left to
    // report them.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}") {
                Ok(()) => EXIT_OK,
                Err(_) => EXIT_IO_ERROR,
            };
        }
        Err(err) => {
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let summary = match summarize_files(&options.files, &options.filter) {
        Ok(summary) => summary,
        Err((path, err)) => {
            let _ = writeln!(stderr, "logsum: {}: {err}", path.display());
            return EXIT_IO_ERROR;
        }
    };

    let report = if options.json {
        render_json(&summary) + "\n"
    } else {
        render_text(&summary)
    };
    match stdout
        .write_all(report.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_OK,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_IO_ERROR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        match parse_args(args) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse_args(args) {
            Err(err) => err.to_string(),
            other => panic!("expected a usage error for {args:?}, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let options = options(&["a.log", "b.log"]);
        assert_eq!(options.filter, Filter::default());
        assert!(!options.json);
        assert_eq!(options.files, [PathBuf::from("a.log"), "b.log".into()]);
    }

    #[test]
    fn all_flags_in_any_order() {
        let options = options(&["a.log", "--json", "--target", "db", "--min-level", "WARN"]);
        assert_eq!(options.filter.min_level, Some(Level::Warn));
        assert_eq!(options.filter.target_prefix.as_deref(), Some("db"));
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("a.log")]);
    }

    #[test]
    fn inline_values() {
        let options = options(&["--min-level=error", "--target=http.", "a.log"]);
        assert_eq!(options.filter.min_level, Some(Level::Error));
        assert_eq!(options.filter.target_prefix.as_deref(), Some("http."));
    }

    #[test]
    fn level_is_case_insensitive() {
        for name in ["warn", "WARN", "Warn", "wArN"] {
            let options = options(&["--min-level", name, "a.log"]);
            assert_eq!(options.filter.min_level, Some(Level::Warn), "{name}");
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let options = options(&["--min-level", "info", "--min-level", "error", "a.log"]);
        assert_eq!(options.filter.min_level, Some(Level::Error));
    }

    #[test]
    fn double_dash_ends_flags() {
        let options = options(&["--json", "--", "--target", "-"]);
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("--target"), "-".into()]);
    }

    #[test]
    fn help() {
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(usage_error(&[]), "no files given");
        assert_eq!(usage_error(&["--json"]), "no files given");
        assert_eq!(
            usage_error(&["--verbose", "a.log"]),
            "unknown option --verbose"
        );
        assert_eq!(usage_error(&["-x", "a.log"]), "unknown option -x");
        assert_eq!(
            usage_error(&["--json=yes", "a.log"]),
            "unknown option --json=yes"
        );
        assert_eq!(
            usage_error(&["a.log", "--target"]),
            "--target requires a value"
        );
        assert_eq!(
            usage_error(&["a.log", "--min-level"]),
            "--min-level requires a value"
        );
        assert_eq!(
            usage_error(&["--min-level", "loud", "a.log"]),
            r#"unknown level "loud" (expected TRACE, DEBUG, INFO, WARN or ERROR)"#
        );
        assert!(usage_error(&["--min-level=", "a.log"]).starts_with("unknown level"));
    }

    fn sample_summary() -> Summary {
        Summary::from_text(
            "t DEBUG a: m\nt INFO a: m\nt INFO a: m\nt INFO b: m\n\
             t WARN a: m\nt ERROR a: m\nt ERROR b: m\nbad line\n",
        )
    }

    #[test]
    fn text_report_format() {
        assert_eq!(
            render_text(&sample_summary()),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
        );
    }

    #[test]
    fn json_report_format() {
        assert_eq!(
            render_json(&sample_summary()),
            r#"{"total":7,"malformed":1,"trace":0,"debug":1,"info":3,"warn":1,"error":2}"#
        );
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(["--bogus", "a.log"], &mut out, &mut err);
        assert_eq!(code, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("unknown option --bogus"), "{err}");
        assert!(err.contains(USAGE), "{err}");
    }

    #[test]
    fn run_reports_unreadable_files() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(["/nonexistent/logsum-test.log"], &mut out, &mut err);
        assert_eq!(code, EXIT_IO_ERROR);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.starts_with("logsum: /nonexistent/logsum-test.log: "),
            "{err}"
        );
    }
}
