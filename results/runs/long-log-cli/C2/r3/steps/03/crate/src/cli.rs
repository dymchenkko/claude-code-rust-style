//! The `logsum` command-line interface.
//!
//! The binary only forwards its arguments and standard streams to [`run`];
//! argument parsing, summarizing and output formatting all live here so
//! they can be tested without spawning a process.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```

use std::error::Error;
use std::ffi::OsString;
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::level::{Level, ParseLevelError};
use crate::summary::Summary;

/// The usage synopsis printed on bad usage and with `--help`.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Exit code for a successful run.
pub const EXIT_SUCCESS: u8 = 0;

/// Exit code when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;

/// Exit code for bad usage, such as an unknown flag or no files.
pub const EXIT_USAGE: u8 = 2;

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.";

/// What the command line asks `logsum` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the help text and exit successfully.
    Help,
    /// Summarize files with the given options.
    Summarize(Options),
}

/// Options for summarizing files, as given on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
}

impl Options {
    /// Returns the filter selecting which records to count.
    #[must_use]
    pub const fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Returns `true` if output should be JSON rather than plain text.
    #[must_use]
    pub const fn json(&self) -> bool {
        self.json
    }

    /// Returns the files to summarize, in command-line order. Never empty.
    #[must_use]
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

/// Parses command-line arguments, excluding the program name.
///
/// Flags and files may appear in any order. Flag values can be given as a
/// separate argument (`--target db`) or inline (`--target=db`). If a flag
/// is repeated, the last value wins. A lone `--` ends flag parsing, so
/// later arguments are treated as files even if they start with `-`.
/// `-h` or `--help` anywhere asks for help, regardless of other arguments.
///
/// # Errors
///
/// Returns a [`UsageError`] if no files are given, a flag is unknown, a
/// flag is missing its value, a value is not valid UTF-8, or the level
/// given to `--min-level` is unknown.
///
/// # Examples
///
/// ```
/// use logsum::Level;
/// use logsum::cli::{Command, parse_args};
///
/// let Command::Summarize(options) = parse_args(["--min-level", "warn", "app.log"].map(Into::into))? else {
///     unreachable!();
/// };
/// assert_eq!(options.filter(), &logsum::Filter::new().min_level(Level::Warn));
/// assert_eq!(options.files(), ["app.log"].map(std::path::PathBuf::from));
/// # Ok::<(), logsum::cli::UsageError>(())
/// ```
pub fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let mut min_level = None;
    let mut target_prefix = None;
    let mut json = false;
    let mut files = Vec::new();
    let mut only_files = false;

    while let Some(arg) = args.next() {
        // Non-UTF-8 arguments cannot be flags, so they must be file names.
        let Some(text) = arg.to_str().filter(|_| !only_files) else {
            files.push(PathBuf::from(arg));
            continue;
        };
        let (flag, inline_value) = match text.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (text, None),
        };
        match flag {
            "--" => only_files = true,
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::new(ErrorKind::UnexpectedValue("--json")));
                }
                json = true;
            }
            "--min-level" => {
                let value = flag_value("--min-level", inline_value, &mut args)?;
                let level = Level::parse_ignore_case(&value)
                    .map_err(|e| UsageError::new(ErrorKind::InvalidLevel(e)))?;
                min_level = Some(level);
            }
            "--target" => {
                target_prefix = Some(flag_value("--target", inline_value, &mut args)?);
            }
            _ if text.starts_with('-') && text != "-" => {
                return Err(UsageError::new(ErrorKind::UnknownFlag(text.to_owned())));
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }

    if files.is_empty() {
        return Err(UsageError::new(ErrorKind::NoFiles));
    }
    let mut filter = Filter::new();
    if let Some(level) = min_level {
        filter = filter.min_level(level);
    }
    if let Some(prefix) = target_prefix {
        filter = filter.target_prefix(prefix);
    }
    Ok(Command::Summarize(Options {
        filter,
        json,
        files,
    }))
}

/// Returns the value of `flag`, either given inline or as the next argument.
fn flag_value(
    flag: &'static str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    let value = args
        .next()
        .ok_or_else(|| UsageError::new(ErrorKind::MissingValue(flag)))?;
    value
        .into_string()
        .map_err(|_not_utf8| UsageError::new(ErrorKind::NotUtf8(flag)))
}

/// Summarizes `files`, counting only the records accepted by `filter`.
///
/// # Errors
///
/// Returns a [`ReadError`] naming the first file that cannot be opened or
/// read.
pub fn summarize_files(files: &[PathBuf], filter: &Filter) -> Result<Summary, ReadError> {
    let mut summary = Summary::new();
    for path in files {
        let read_error = |source| ReadError {
            path: path.clone(),
            source,
        };
        let file = File::open(path).map_err(read_error)?;
        summary
            .read_filtered(BufReader::new(file), filter)
            .map_err(read_error)?;
    }
    Ok(summary)
}

/// Formats a summary as plain text, one `name: count` line per field.
///
/// # Examples
///
/// ```
/// use logsum::Summary;
/// use logsum::cli::format_text;
///
/// let text = format_text(&Summary::from_text("t INFO app: x\nbad"));
/// assert_eq!(text, "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 1\nwarn: 0\nerror: 0\n");
/// ```
#[must_use]
pub fn format_text(summary: &Summary) -> String {
    let mut out = String::new();
    for (name, count) in fields(summary) {
        // Writing to a `String` cannot fail.
        let _ = writeln!(out, "{name}: {count}");
    }
    out
}

/// Formats a summary as a single line of JSON, including the newline.
///
/// # Examples
///
/// ```
/// use logsum::Summary;
/// use logsum::cli::format_json;
///
/// let json = format_json(&Summary::from_text("t INFO app: x\nbad"));
/// assert_eq!(
///     json,
///     "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":0}\n"
/// );
/// ```
#[must_use]
pub fn format_json(summary: &Summary) -> String {
    let mut out = String::from("{");
    for (i, (name, count)) in fields(summary).enumerate() {
        if i > 0 {
            out.push(',');
        }
        // Names are fixed lowercase words and counts are integers, so no
        // escaping is needed. Writing to a `String` cannot fail.
        let _ = write!(out, "\"{name}\":{count}");
    }
    out.push_str("}\n");
    out
}

/// The output fields in their fixed order.
fn fields(summary: &Summary) -> impl Iterator<Item = (&'static str, u64)> + '_ {
    [
        ("total", summary.record_count()),
        ("malformed", summary.malformed_count()),
    ]
    .into_iter()
    .chain(
        summary
            .level_counts()
            .map(|(level, count)| (level_key(level), count)),
    )
}

const fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}

/// Runs `logsum` with the given arguments (excluding the program name) and
/// returns the process exit code.
///
/// The summary or help text goes to `stdout`; usage and read errors go to
/// `stderr`. Nothing is written to `stdout` unless every file was read
/// successfully.
///
/// Exit codes are [`EXIT_SUCCESS`], [`EXIT_FAILURE`] if a file cannot be
/// read or output cannot be written, and [`EXIT_USAGE`] for bad usage.
pub fn run(
    args: impl IntoIterator<Item = OsString>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return write_output(stdout, stderr, &format!("{USAGE}\n\n{HELP}\n"));
        }
        Err(e) => {
            // If stderr itself is broken there is nowhere left to report to.
            let _ = writeln!(stderr, "logsum: {e}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let summary = match summarize_files(options.files(), options.filter()) {
        Ok(summary) => summary,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}");
            return EXIT_FAILURE;
        }
    };

    let output = if options.json() {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    write_output(stdout, stderr, &output)
}

fn write_output(stdout: &mut dyn Write, stderr: &mut dyn Write, output: &str) -> u8 {
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_SUCCESS,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {e}");
            EXIT_FAILURE
        }
    }
}

/// The error returned by [`parse_args`] for bad usage.
///
/// Its [`Display`](fmt::Display) output is a short, user-facing
/// description such as `missing value for --target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    NoFiles,
    UnknownFlag(String),
    MissingValue(&'static str),
    UnexpectedValue(&'static str),
    NotUtf8(&'static str),
    InvalidLevel(ParseLevelError),
}

impl UsageError {
    const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::NoFiles => f.write_str("no input files"),
            ErrorKind::UnknownFlag(flag) => write!(f, "unknown option {flag:?}"),
            ErrorKind::MissingValue(flag) => write!(f, "missing value for {flag}"),
            ErrorKind::UnexpectedValue(flag) => write!(f, "{flag} does not take a value"),
            ErrorKind::NotUtf8(flag) => write!(f, "value for {flag} is not valid UTF-8"),
            ErrorKind::InvalidLevel(e) => write!(f, "invalid value for --min-level: {e}"),
        }
    }
}

impl Error for UsageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            ErrorKind::InvalidLevel(e) => Some(e),
            _ => None,
        }
    }
}

/// The error returned by [`summarize_files`] when a file cannot be read.
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    source: io::Error,
}

impl ReadError {
    /// Returns the path of the file that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.source)
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn options(list: &[&str]) -> Options {
        match parse_args(args(list)) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("{list:?} should parse to options, got {other:?}"),
        }
    }

    fn usage_error(list: &[&str]) -> UsageError {
        match parse_args(args(list)) {
            Err(e) => e,
            Ok(command) => panic!("{list:?} should be a usage error, got {command:?}"),
        }
    }

    #[test]
    fn files_only_uses_defaults() {
        let options = options(&["a.log", "b.log"]);
        assert_eq!(options.filter(), &Filter::new());
        assert!(!options.json());
        assert_eq!(
            options.files(),
            [PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
    }

    #[test]
    fn parses_all_flags_in_any_order() {
        let options = options(&[
            "a.log",
            "--json",
            "--target",
            "db",
            "--min-level",
            "WARN",
            "b.log",
        ]);
        assert_eq!(
            options.filter(),
            &Filter::new().min_level(Level::Warn).target_prefix("db")
        );
        assert!(options.json());
        assert_eq!(options.files().len(), 2);
    }

    #[test]
    fn min_level_is_case_insensitive() {
        for value in ["warn", "Warn", "WARN"] {
            let options = options(&["--min-level", value, "a.log"]);
            assert_eq!(options.filter(), &Filter::new().min_level(Level::Warn));
        }
    }

    #[test]
    fn accepts_inline_values() {
        let options = options(&["--min-level=error", "--target=http.", "a.log"]);
        assert_eq!(
            options.filter(),
            &Filter::new().min_level(Level::Error).target_prefix("http.")
        );
    }

    #[test]
    fn last_repeated_flag_wins() {
        let options = options(&["--target", "a", "--target", "b", "x.log"]);
        assert_eq!(options.filter(), &Filter::new().target_prefix("b"));
    }

    #[test]
    fn double_dash_ends_flags() {
        let options = options(&["--", "--json", "-x"]);
        assert!(!options.json());
        assert_eq!(
            options.files(),
            [PathBuf::from("--json"), PathBuf::from("-x")]
        );
    }

    #[test]
    fn lone_dash_is_a_file_name() {
        assert_eq!(options(&["-"]).files(), [PathBuf::from("-")]);
    }

    #[test]
    fn help_wins_over_other_arguments() {
        assert_eq!(parse_args(args(&["--help"])), Ok(Command::Help));
        assert_eq!(parse_args(args(&["-h", "--bogus"])), Ok(Command::Help));
    }

    #[test]
    fn rejects_no_files() {
        assert_eq!(usage_error(&[]).kind, ErrorKind::NoFiles);
        assert_eq!(usage_error(&["--json"]).kind, ErrorKind::NoFiles);
        assert_eq!(usage_error(&["--"]).kind, ErrorKind::NoFiles);
    }

    #[test]
    fn rejects_unknown_flags() {
        for flag in ["--verbose", "-v", "--JSON", "--min-level-x=1"] {
            assert_eq!(
                usage_error(&[flag, "a.log"]).kind,
                ErrorKind::UnknownFlag(flag.to_owned())
            );
        }
    }

    #[test]
    fn rejects_missing_values() {
        assert_eq!(
            usage_error(&["a.log", "--min-level"]).kind,
            ErrorKind::MissingValue("--min-level")
        );
        assert_eq!(
            usage_error(&["a.log", "--target"]).kind,
            ErrorKind::MissingValue("--target")
        );
    }

    #[test]
    fn rejects_unknown_level() {
        let e = usage_error(&["--min-level", "warning", "a.log"]);
        assert!(matches!(e.kind, ErrorKind::InvalidLevel(_)));
        assert_eq!(
            e.to_string(),
            "invalid value for --min-level: unknown level \"warning\", \
             expected one of TRACE, DEBUG, INFO, WARN, ERROR"
        );
        assert!(e.source().is_some());
    }

    #[test]
    fn rejects_value_for_json() {
        assert_eq!(
            usage_error(&["--json=yes", "a.log"]).kind,
            ErrorKind::UnexpectedValue("--json")
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![b'f', 0xff]);

        let Ok(Command::Summarize(options)) = parse_args([bad.clone()]) else {
            panic!("non-UTF-8 file name should be accepted");
        };
        assert_eq!(options.files(), [PathBuf::from(bad.clone())]);

        let e = parse_args([OsString::from("--target"), bad, OsString::from("a.log")]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotUtf8("--target"));
    }

    #[test]
    fn text_output_has_exact_form() {
        let summary = Summary::from_text(
            "t DEBUG a: x\nt INFO a: x\nt INFO a: x\nt INFO a: x\nt WARN a: x\n\
             t ERROR a: x\nt ERROR a: x\nbad",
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
        let code = run(args(&["--bogus", "a.log"]), &mut out, &mut err);
        assert_eq!(code, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert_eq!(
            err,
            format!("logsum: unknown option \"--bogus\"\n{USAGE}\n")
        );
    }

    #[test]
    fn run_reports_unreadable_file_with_exit_code_1() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(args(&["/nonexistent/logsum-test.log"]), &mut out, &mut err);
        assert_eq!(code, EXIT_FAILURE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.starts_with("logsum: cannot read /nonexistent/logsum-test.log: "),
            "{err}"
        );
    }

    #[test]
    fn run_prints_help_to_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(args(&["--help"]), &mut out, &mut err), EXIT_SUCCESS);
        assert!(String::from_utf8(out).unwrap().starts_with(USAGE));
        assert!(err.is_empty());
    }
}
