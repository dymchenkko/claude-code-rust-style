//! The `logsum` command-line interface.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```
//!
//! The binary only forwards its arguments and standard streams to [`run`], so the whole
//! command can be exercised from tests without spawning a process.

use std::ffi::OsString;
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// Exit code for a successful run.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when an input file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// One-line usage synopsis, printed for `--help` and after usage errors.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.";

/// What the command line asks `logsum` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Summarize files.
    Summarize(Options),
    /// Print help and exit.
    Help,
}

/// Options for summarizing files, parsed from the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
}

impl Options {
    /// Returns the filter selecting which records are counted.
    #[must_use]
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Returns `true` if output should be JSON.
    #[must_use]
    pub fn json(&self) -> bool {
        self.json
    }

    /// Returns the files to summarize, in command-line order. Never empty.
    #[must_use]
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

/// The error returned by [`parse_args`] for invalid command-line usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    message: String,
}

impl UsageError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UsageError {}

/// Parses command-line arguments, not including the program name.
///
/// Flags may be given as `--flag VALUE` or `--flag=VALUE` and may appear before, after or
/// between file names. A flag given more than once uses its last value. Everything after `--`
/// is treated as a file name.
///
/// # Errors
///
/// Returns a [`UsageError`] if no files are given, a flag is unknown, a flag is missing its
/// value, or the level is not a known level name.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let mut filter = Filter::new();
    let mut json = false;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        // Non-UTF-8 arguments can only be file names.
        let Some(text) = arg.to_str() else {
            files.push(PathBuf::from(arg));
            continue;
        };
        if text == "--" {
            files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        if text == "-h" || text == "--help" {
            return Ok(Command::Help);
        }
        if !text.starts_with('-') || text == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        match name {
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::new("--json does not take a value"));
                }
                json = true;
            }
            "--min-level" => {
                let value = flag_value(name, inline_value, &mut args)?;
                let level = Level::parse_ignore_case(&value).map_err(|_| {
                    UsageError::new(format!(
                        "unknown level {value:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
                    ))
                })?;
                filter = filter.with_min_level(level);
            }
            "--target" => {
                let value = flag_value(name, inline_value, &mut args)?;
                filter = filter.with_target_prefix(value);
            }
            _ => return Err(UsageError::new(format!("unknown option {text:?}"))),
        }
    }

    if files.is_empty() {
        return Err(UsageError::new("no input files"));
    }
    Ok(Command::Summarize(Options {
        filter,
        json,
        files,
    }))
}

/// Returns the value of flag `name`, taken from `--name=VALUE` or else from the next argument.
///
/// A following argument that looks like a flag (`--...`) is not taken as the value, so that
/// `--target --json` reports a missing value rather than silently using `--json`. Such values
/// can still be given as `--target=--json`.
fn flag_value(
    name: &str,
    inline_value: Option<String>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value);
    }
    let missing = || UsageError::new(format!("{name} requires a value"));
    let value = args.next().ok_or_else(missing)?;
    let value = value
        .into_string()
        .map_err(|_| UsageError::new(format!("value for {name} is not valid UTF-8")))?;
    if value.starts_with("--") {
        return Err(missing());
    }
    Ok(value)
}

/// Runs `logsum` with the given arguments (not including the program name) and returns the
/// process exit code.
///
/// The summary is written to `stdout`; usage messages and errors go to `stderr`. Nothing is
/// written to `stdout` unless every file was read successfully.
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    // Failures to write diagnostics to stderr are ignored: there is nowhere left to report them.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}\n\n{HELP}") {
                Ok(()) => EXIT_SUCCESS,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(err) => {
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let summary = match summarize_files(&options) {
        Ok(summary) => summary,
        Err(message) => {
            let _ = writeln!(stderr, "logsum: {message}");
            return EXIT_FAILURE;
        }
    };

    let output = if options.json {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_SUCCESS,
        // A closed pipe (e.g. `logsum ... | head -1`) is not worth a message.
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => EXIT_FAILURE,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_FAILURE
        }
    }
}

/// Summarizes all files in `options`, or describes the first file that could not be read.
fn summarize_files(options: &Options) -> Result<Summary, String> {
    let mut summary = Summary::new();
    for path in &options.files {
        File::open(path)
            .and_then(|file| summary.add_reader(BufReader::new(file), &options.filter))
            .map_err(|err| format!("{}: {err}", path.display()))?;
    }
    Ok(summary)
}

/// Formats `summary` as the plain-text report, one `name: count` pair per line.
///
/// `total` is the number of counted records; it does not include malformed lines.
///
/// ```
/// use logsum::{Summary, cli::format_text};
///
/// let summary = Summary::from_text("t INFO a: m\nbad\n");
/// assert_eq!(
///     format_text(&summary),
///     "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 1\nwarn: 0\nerror: 0\n"
/// );
/// ```
#[must_use]
pub fn format_text(summary: &Summary) -> String {
    let mut out = String::new();
    for (name, count) in report_fields(summary) {
        // Writing to a String cannot fail.
        let _ = writeln!(out, "{name}: {count}");
    }
    out
}

/// Formats `summary` as a single line of JSON with the same fields as [`format_text`].
///
/// ```
/// use logsum::{Summary, cli::format_json};
///
/// let summary = Summary::from_text("t INFO a: m\nbad\n");
/// assert_eq!(
///     format_json(&summary),
///     "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":0}\n"
/// );
/// ```
#[must_use]
pub fn format_json(summary: &Summary) -> String {
    let mut out = String::from("{");
    for (i, (name, count)) in report_fields(summary).enumerate() {
        if i > 0 {
            out.push(',');
        }
        // Field names are fixed ASCII identifiers, so they need no JSON escaping.
        let _ = write!(out, "\"{name}\":{count}");
    }
    out.push_str("}\n");
    out
}

/// The report's fields in output order.
fn report_fields(summary: &Summary) -> impl Iterator<Item = (&'static str, u64)> + '_ {
    [
        ("total", summary.records()),
        ("malformed", summary.malformed()),
    ]
    .into_iter()
    .chain(
        summary
            .level_counts()
            .map(|(level, count)| (level_key(level), count)),
    )
}

/// The lowercase report key for `level`.
const fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        match parse_args(args.iter().copied()) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        parse_args(args.iter().copied()).unwrap_err().to_string()
    }

    #[test]
    fn files_only() {
        let opts = options(&["a.log", "b.log"]);
        assert_eq!(
            opts.files(),
            [PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert_eq!(opts.filter(), &Filter::new());
        assert!(!opts.json());
    }

    #[test]
    fn all_flags_in_both_forms_and_any_position() {
        let expected = Filter::new()
            .with_min_level(Level::Warn)
            .with_target_prefix("db");
        for args in [
            &["--min-level", "WARN", "--target", "db", "--json", "a.log"][..],
            &["a.log", "--json", "--min-level=warn", "--target=db"][..],
            &["--target", "db", "a.log", "--min-level", "Warn", "--json"][..],
        ] {
            let opts = options(args);
            assert_eq!(opts.filter(), &expected, "{args:?}");
            assert!(opts.json());
            assert_eq!(opts.files(), [PathBuf::from("a.log")]);
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let opts = options(&["--min-level", "error", "--min-level", "debug", "a"]);
        assert_eq!(opts.filter().min_level(), Some(Level::Debug));
    }

    #[test]
    fn double_dash_ends_options() {
        let opts = options(&["--", "--json", "-x"]);
        assert!(!opts.json());
        assert_eq!(opts.files(), [PathBuf::from("--json"), PathBuf::from("-x")]);
    }

    #[test]
    fn inline_value_may_start_with_dashes() {
        let opts = options(&["--target=--odd", "a"]);
        assert_eq!(opts.filter().target_prefix(), Some("--odd"));
    }

    #[test]
    fn help() {
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(usage_error(&[]), "no input files");
        assert_eq!(usage_error(&["--json"]), "no input files");
        assert_eq!(
            usage_error(&["--verbose", "a"]),
            "unknown option \"--verbose\""
        );
        assert_eq!(usage_error(&["-v", "a"]), "unknown option \"-v\"");
        assert_eq!(
            usage_error(&["a", "--min-level"]),
            "--min-level requires a value"
        );
        assert_eq!(usage_error(&["a", "--target"]), "--target requires a value");
        assert_eq!(
            usage_error(&["--target", "--json", "a"]),
            "--target requires a value"
        );
        assert_eq!(
            usage_error(&["--json=yes", "a"]),
            "--json does not take a value"
        );
        assert_eq!(
            usage_error(&["--min-level", "fatal", "a"]),
            "unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert!(usage_error(&["--min-level=", "a"]).starts_with("unknown level \"\""));
    }

    #[test]
    fn text_format_matches_spec() {
        let summary = Summary::from_text(
            "t DEBUG a: m\nt INFO a: m\nt INFO a: m\nt INFO a: m\nt WARN a: m\n\
             t ERROR a: m\nt ERROR a: m\nbad\n",
        );
        assert_eq!(
            format_text(&summary),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
        );
        assert_eq!(
            format_json(&summary),
            "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
        );
    }

    #[test]
    fn run_reports_usage_errors_with_exit_code_2() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--bogus"], &mut out, &mut err), EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert_eq!(
            err,
            format!("logsum: unknown option \"--bogus\"\n{USAGE}\n")
        );
    }

    #[test]
    fn run_prints_help_to_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--help"], &mut out, &mut err), EXIT_SUCCESS);
        assert!(String::from_utf8(out).unwrap().starts_with(USAGE));
        assert!(err.is_empty());
    }

    #[test]
    fn run_reports_unreadable_file_with_exit_code_1() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(["/nonexistent/logsum-test.log"], &mut out, &mut err);
        assert_eq!(code, EXIT_FAILURE);
        assert!(out.is_empty());
        assert!(
            String::from_utf8(err)
                .unwrap()
                .starts_with("logsum: /nonexistent/logsum-test.log: ")
        );
    }
}
