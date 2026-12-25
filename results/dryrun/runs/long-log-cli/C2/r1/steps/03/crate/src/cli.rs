//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`], which parses the arguments,
//! summarizes the files and writes the report.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// Exit code when the summary was printed (or help was requested).
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when a file could not be read or the report could not be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
pub const EXIT_USAGE: u8 = 2;

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.
";

/// Runs `logsum` with the given arguments (excluding the program name).
///
/// The report goes to `stdout`; usage and file errors go to `stderr`.
/// Returns the process exit code: [`EXIT_SUCCESS`], [`EXIT_FAILURE`] or
/// [`EXIT_USAGE`].
///
/// # Examples
///
/// ```
/// let mut out = Vec::new();
/// let mut err = Vec::new();
/// let code = logsum::cli::run(["--bogus".into()], &mut out, &mut err);
/// assert_eq!(code, logsum::cli::EXIT_USAGE);
/// assert!(out.is_empty());
/// ```
pub fn run(
    args: impl IntoIterator<Item = OsString>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    // Failures writing to stderr are ignored: there is nowhere left to report them.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match write!(stdout, "{USAGE}\n\n{HELP}") {
                Ok(()) => EXIT_SUCCESS,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(err) => {
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let mut total = Summary::new();
    for path in &options.files {
        match summarize_file(path, &options.filter) {
            Ok(summary) => total.merge(summary),
            Err(err) => {
                let _ = writeln!(stderr, "logsum: {}: {err}", path.display());
                return EXIT_FAILURE;
            }
        }
    }

    let report = if options.json {
        total.to_json()
    } else {
        // `to_text` already ends in a newline; strip it so both formats share
        // the `writeln!` below.
        let mut text = total.to_text();
        text.pop();
        text
    };
    match writeln!(stdout, "{report}").and_then(|()| stdout.flush()) {
        Ok(()) => EXIT_SUCCESS,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_FAILURE
        }
    }
}

fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::new();
    summary.add_reader(BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Summarize(Options),
    Help,
}

#[derive(Debug, PartialEq, Eq)]
struct Options {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
}

/// Invalid command-line usage, with a short human-readable reason.
#[derive(Debug, PartialEq, Eq)]
struct UsageError(String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let mut filter = Filter::new();
    let mut json = false;
    let mut files = Vec::new();
    let mut only_files = false;

    while let Some(arg) = args.next() {
        // Non-UTF-8 arguments can only be file names.
        let Some(text) = arg.to_str().filter(|_| !only_files) else {
            files.push(PathBuf::from(arg));
            continue;
        };
        let (flag, inline_value) = match text.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (text, None),
        };
        let mut value = || match inline_value.clone() {
            Some(value) => Ok(value),
            None => args
                .next()
                .ok_or_else(|| UsageError(format!("missing value for {flag}")))?
                .into_string()
                .map_err(|_| UsageError(format!("value for {flag} is not valid UTF-8"))),
        };
        match flag {
            "--min-level" => {
                let name = value()?;
                let level = Level::parse_ignore_case(&name).map_err(|_| {
                    UsageError(format!(
                        "unknown level {name:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
                    ))
                })?;
                filter = filter.min_level(level);
            }
            "--target" => filter = filter.target_prefix(value()?),
            "--json" if inline_value.is_none() => json = true,
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--" if inline_value.is_none() => only_files = true,
            _ if text.starts_with('-') && text != "-" => {
                return Err(UsageError(format!("unknown option {text:?}")));
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }

    if files.is_empty() {
        return Err(UsageError("no input files".to_owned()));
    }
    Ok(Command::Summarize(Options {
        filter,
        json,
        files,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().map(OsString::from))
    }

    fn options(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse(args) {
            Err(err) => err.to_string(),
            other => panic!("expected usage error, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let options = options(&["a.log", "b.log"]);
        assert_eq!(options.filter, Filter::new());
        assert!(!options.json);
        assert_eq!(
            options.files,
            [PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
    }

    #[test]
    fn all_flags_in_any_position() {
        let options = options(&[
            "a.log",
            "--min-level",
            "warn",
            "--json",
            "b.log",
            "--target",
            "http",
        ]);
        assert_eq!(
            options.filter,
            Filter::new().min_level(Level::Warn).target_prefix("http")
        );
        assert!(options.json);
        assert_eq!(options.files.len(), 2);
    }

    #[test]
    fn values_may_be_attached_with_equals() {
        let options = options(&["--min-level=ERROR", "--target=db", "x"]);
        assert_eq!(
            options.filter,
            Filter::new().min_level(Level::Error).target_prefix("db")
        );
    }

    #[test]
    fn level_is_case_insensitive() {
        for name in ["WARN", "warn", "Warn"] {
            assert_eq!(
                options(&["--min-level", name, "x"]).filter,
                Filter::new().min_level(Level::Warn)
            );
        }
    }

    #[test]
    fn later_flags_override_earlier_ones() {
        let options = options(&["--min-level", "info", "--min-level", "error", "x"]);
        assert_eq!(options.filter, Filter::new().min_level(Level::Error));
    }

    #[test]
    fn double_dash_ends_options() {
        let options = options(&["--", "--json", "-x"]);
        assert!(!options.json);
        assert_eq!(
            options.files,
            [PathBuf::from("--json"), PathBuf::from("-x")]
        );
    }

    #[test]
    fn target_value_may_look_like_a_flag() {
        let options = options(&["--target", "--json", "x"]);
        assert_eq!(options.filter, Filter::new().target_prefix("--json"));
        assert!(!options.json);
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["x", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(usage_error(&[]), "no input files");
        assert_eq!(usage_error(&["--json"]), "no input files");
        assert_eq!(usage_error(&["--bogus", "x"]), "unknown option \"--bogus\"");
        assert_eq!(usage_error(&["-j", "x"]), "unknown option \"-j\"");
        assert_eq!(
            usage_error(&["--json=yes", "x"]),
            "unknown option \"--json=yes\""
        );
        assert_eq!(
            usage_error(&["x", "--min-level"]),
            "missing value for --min-level"
        );
        assert_eq!(
            usage_error(&["x", "--target"]),
            "missing value for --target"
        );
        assert!(usage_error(&["--min-level", "loud", "x"]).contains("unknown level \"loud\""));
        assert!(usage_error(&["--min-level=", "x"]).contains("unknown level \"\""));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![b'f', 0xff]);
        let Ok(Command::Summarize(options)) = parse_args([bad.clone()]) else {
            panic!("non-UTF-8 file name should be accepted");
        };
        assert_eq!(options.files, [PathBuf::from(bad.clone())]);

        let err = parse_args([OsString::from("--target"), bad, OsString::from("x")]).unwrap_err();
        assert_eq!(err.to_string(), "value for --target is not valid UTF-8");
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run([OsString::from("--min-level")], &mut out, &mut err);
        assert_eq!(code, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert_eq!(
            err,
            format!("logsum: missing value for --min-level\n{USAGE}\n")
        );
    }

    #[test]
    fn run_reports_missing_files() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            [OsString::from("/nonexistent/logsum-test.log")],
            &mut out,
            &mut err,
        );
        assert_eq!(code, EXIT_FAILURE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.starts_with("logsum: /nonexistent/logsum-test.log: "),
            "{err}"
        );
    }
}
