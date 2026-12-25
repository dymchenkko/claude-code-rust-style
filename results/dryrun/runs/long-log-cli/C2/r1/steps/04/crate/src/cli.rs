//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`], which parses the arguments,
//! summarizes the files and writes the report.

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// Exit code when the summary was printed (or help was requested).
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when at least one file could not be read, or the report could not
/// be written.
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

    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let (total, failures) = summarize_files(&options.files, &options.filter, threads);
    for failure in &failures {
        let path = options.files[failure.index].display();
        let _ = writeln!(stderr, "logsum: cannot read {path}: {}", failure.error);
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
        Ok(()) if failures.is_empty() => EXIT_SUCCESS,
        Ok(()) => EXIT_FAILURE,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_FAILURE
        }
    }
}

/// A file that could not be read.
#[derive(Debug)]
struct Failure {
    /// Position of the file in the list passed to [`summarize_files`].
    index: usize,
    error: io::Error,
}

/// Summarizes `files` on up to `threads` worker threads.
///
/// Returns the combined summary of every file that was read completely, and
/// the files that could not be read, in the order they were given. A file
/// that fails part-way through contributes nothing to the summary.
fn summarize_files(
    files: &[PathBuf],
    filter: &Filter,
    threads: NonZeroUsize,
) -> (Summary, Vec<Failure>) {
    // Workers pull the next unclaimed file index, so a few huge files don't
    // leave the other threads idle the way a fixed split would.
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::new();
        let mut failures = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = files.get(index) else {
                return (summary, failures);
            };
            match summarize_file(path, filter) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(error) => failures.push(Failure { index, error }),
            }
        }
    };

    let threads = threads.get().min(files.len()).max(1);
    let results: Vec<(Summary, Vec<Failure>)> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });

    let mut total = Summary::new();
    let mut failures = Vec::new();
    for (summary, worker_failures) in results {
        total.merge(summary);
        failures.extend(worker_failures);
    }
    failures.sort_by_key(|failure| failure.index);
    (total, failures)
}

fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    const BUFFER_SIZE: usize = 64 * 1024;
    let mut summary = Summary::new();
    summary.add_reader(
        BufReader::with_capacity(BUFFER_SIZE, File::open(path)?),
        filter,
    )?;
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

    /// Creates a fresh, empty directory for one test.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("logsum-cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_logs(dir: &Path, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let path = dir.join(format!("{i}.log"));
                // File i holds i INFO lines, one ERROR line and one malformed line.
                let mut text = "t INFO app: x\n".repeat(i);
                text.push_str("t ERROR db: y\nmalformed\n");
                std::fs::write(&path, text).unwrap();
                path
            })
            .collect()
    }

    fn threads(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    #[test]
    fn summarize_files_matches_sequential_for_any_thread_count() {
        let dir = temp_dir("threads");
        let files = write_logs(&dir, 25);
        let mut expected = Summary::new();
        for path in &files {
            expected.merge(summarize_file(path, &Filter::new()).unwrap());
        }
        assert_eq!(expected.count(Level::Info), (0..25).sum::<u64>());
        assert_eq!(expected.malformed(), 25);

        for n in [1, 2, 3, 8, 25, 100] {
            let (summary, failures) = summarize_files(&files, &Filter::new(), threads(n));
            assert!(failures.is_empty());
            assert_eq!(summary, expected, "{n} threads");
        }
    }

    #[test]
    fn summarize_files_applies_filter() {
        let dir = temp_dir("filter");
        let files = write_logs(&dir, 5);
        let filter = Filter::new().min_level(Level::Warn);
        let (summary, failures) = summarize_files(&files, &filter, threads(4));
        assert!(failures.is_empty());
        assert_eq!(summary.records(), 5);
        assert_eq!(summary.count(Level::Error), 5);
        assert_eq!(summary.malformed(), 5);
    }

    #[test]
    fn summarize_files_skips_unreadable_files_and_reports_them_in_order() {
        let dir = temp_dir("failures");
        let mut files = write_logs(&dir, 3);
        files.insert(2, dir.join("missing-b.log"));
        files.insert(0, dir.join("missing-a.log"));
        files.push(dir.clone()); // a directory cannot be read as a file

        let (summary, failures) = summarize_files(&files, &Filter::new(), threads(3));
        assert_eq!(
            failures.iter().map(|f| f.index).collect::<Vec<_>>(),
            [0, 3, 5]
        );
        assert_eq!(failures[0].error.kind(), io::ErrorKind::NotFound);
        assert_eq!(summary.count(Level::Error), 3);
        assert_eq!(summary.count(Level::Info), 3);
    }

    #[test]
    fn summarize_files_with_no_files_is_empty() {
        let (summary, failures) = summarize_files(&[], &Filter::new(), threads(4));
        assert_eq!(summary, Summary::new());
        assert!(failures.is_empty());
    }

    #[test]
    fn run_continues_past_unreadable_files() {
        let dir = temp_dir("run");
        let files = write_logs(&dir, 2);
        let missing = dir.join("missing.log");
        let args = [
            OsString::from("--json"),
            missing.clone().into(),
            files[0].clone().into(),
            files[1].clone().into(),
        ];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(args, &mut out, &mut err);
        assert_eq!(code, EXIT_FAILURE);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"total\":3,\"malformed\":2,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":2}\n"
        );
        let err = String::from_utf8(err).unwrap();
        let prefix = format!("logsum: cannot read {}: ", missing.display());
        assert!(err.starts_with(&prefix), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
    }
}
