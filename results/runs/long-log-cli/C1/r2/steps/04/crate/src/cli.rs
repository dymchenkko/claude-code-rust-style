//! The `logsum` command-line interface.
//!
//! The binary only forwards its arguments and standard streams to [`run`],
//! so the whole command-line behavior can be tested from here.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::num::NonZeroUsize;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::filter::Filter;
use crate::record::Level;
use crate::summary::Summary;

/// The usage line printed for `--help` and after usage errors.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN or ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.";

/// Exit code for a successful run.
pub const EXIT_OK: u8 = 0;
/// Exit code when a file cannot be read or the output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for bad command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// What the command line asks `logsum` to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print help and exit.
    Help,
    /// Summarize files.
    Summarize(Options),
}

/// The options for summarizing files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of plain text.
    pub json: bool,
    /// The files to summarize, in order. Never empty after parsing.
    pub files: Vec<PathBuf>,
}

/// A problem with the command-line arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsageError {
    /// No files were given.
    NoFiles,
    /// An argument starting with `-` is not a known flag.
    UnknownFlag(String),
    /// A flag that needs a value was given none.
    MissingValue(&'static str),
    /// A flag that takes no value was given one with `=`.
    UnexpectedValue(&'static str),
    /// The value of `--min-level` is not a level name.
    UnknownLevel(String),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no files given"),
            UsageError::UnknownFlag(flag) => write!(f, "unknown flag {flag:?}"),
            UsageError::MissingValue(flag) => write!(f, "{flag} needs a value"),
            UsageError::UnexpectedValue(flag) => write!(f, "{flag} does not take a value"),
            UsageError::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?}, expected one of TRACE, DEBUG, INFO, WARN or ERROR"
            ),
        }
    }
}

impl Error for UsageError {}

/// Parses the command-line arguments, not including the program name.
///
/// Flags may appear anywhere among the files and may be written either as
/// `--flag VALUE` or `--flag=VALUE`. If a flag is repeated, the last value
/// wins. Everything after `--` is treated as a file, and so is a lone `-`.
///
/// A flag's value is taken from the next argument unless that argument
/// starts with `--`, in which case the value is considered missing (so
/// `--target --json` is an error rather than a search for targets starting
/// with `--json`). Use `--target=--json` if that really is the prefix.
///
/// # Errors
///
/// Returns a [`UsageError`] if the arguments are not valid.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut options = Options::default();
    let mut args = args.into_iter();
    let mut only_files = false;

    while let Some(arg) = args.next() {
        let flag = match arg.to_str() {
            Some(s) if !only_files && s.starts_with('-') && s != "-" => s,
            _ => {
                options.files.push(arg.into());
                continue;
            }
        };
        let (name, inline_value) = match flag.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (flag, None),
        };
        match name {
            "--" => only_files = true,
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::UnexpectedValue("--json"));
                }
                options.json = true;
            }
            "--min-level" => {
                let value = take_value("--min-level", inline_value, &mut args)?;
                options.filter.min_level = Some(parse_level(&value)?);
            }
            "--target" => {
                let value = take_value("--target", inline_value, &mut args)?;
                options.filter.target_prefix = Some(value);
            }
            _ => return Err(UsageError::UnknownFlag(flag.to_owned())),
        }
    }

    if options.files.is_empty() {
        return Err(UsageError::NoFiles);
    }
    Ok(Command::Summarize(options))
}

/// Returns the value of `flag`: the inline `=VALUE` if there is one, or else
/// the next argument.
fn take_value(
    flag: &'static str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    match args.next() {
        Some(value) if !value.to_string_lossy().starts_with("--") => {
            Ok(value.to_string_lossy().into_owned())
        }
        _ => Err(UsageError::MissingValue(flag)),
    }
}

/// Parses a level name case-insensitively.
fn parse_level(value: &str) -> Result<Level, UsageError> {
    value
        .to_ascii_uppercase()
        .parse()
        .map_err(|_| UsageError::UnknownLevel(value.to_owned()))
}

/// Runs `logsum` with the given arguments (not including the program name)
/// and returns the process exit code.
///
/// The summary goes to `stdout`; usage and file errors go to `stderr`. A
/// file that cannot be read is reported and left out of the summary, the
/// other files are still summarized, and the exit code is [`EXIT_FAILURE`].
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    // Failures to write to stderr are ignored: there is nowhere left to
    // report them.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}\n\n{HELP}") {
                Ok(()) => EXIT_OK,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(error) => {
            let _ = writeln!(stderr, "logsum: {error}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let (summary, errors) = summarize_files(&options.files, &options.filter);
    for error in &errors {
        let _ = writeln!(stderr, "logsum: {error}");
    }

    let report = if options.json {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    if let Err(error) = stdout
        .write_all(report.as_bytes())
        .and_then(|()| stdout.flush())
    {
        let _ = writeln!(stderr, "logsum: cannot write output: {error}");
        return EXIT_FAILURE;
    }
    if errors.is_empty() {
        EXIT_OK
    } else {
        EXIT_FAILURE
    }
}

/// A file that could not be read.
#[derive(Debug)]
pub struct FileError {
    /// The path as given on the command line.
    pub path: PathBuf,
    /// Why the file could not be read.
    pub error: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read {}: {}", self.path.display(), self.error)
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}

/// Summarizes `files` in parallel and returns the combined summary of the
/// files that could be read, along with an error for each file that could
/// not, in the order the files were given.
///
/// A file that fails partway through contributes nothing to the summary.
/// Uses up to one thread per available CPU.
pub fn summarize_files(files: &[PathBuf], filter: &Filter) -> (Summary, Vec<FileError>) {
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    summarize_files_with_threads(files, filter, threads)
}

/// Like [`summarize_files`], but with at most `max_threads` worker threads.
fn summarize_files_with_threads(
    files: &[PathBuf],
    filter: &Filter,
    max_threads: usize,
) -> (Summary, Vec<FileError>) {
    let threads = max_threads.clamp(1, files.len().max(1));
    // Workers claim files one at a time from a shared counter, so a few
    // large files do not leave the other threads idle.
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut summary = Summary::default();
        let mut errors = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = files.get(index) else {
                return (summary, errors);
            };
            match summarize_file(path, filter) {
                Ok(file_summary) => summary.merge(file_summary),
                Err(error) => errors.push((
                    index,
                    FileError {
                        path: path.clone(),
                        error,
                    },
                )),
            }
        }
    };

    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| panic::resume_unwind(panic))
            })
            .collect()
    });

    let mut summary = Summary::default();
    let mut errors = Vec::new();
    for (worker_summary, worker_errors) in results {
        summary.merge(worker_summary);
        errors.extend(worker_errors);
    }
    errors.sort_by_key(|&(index, _)| index);
    (
        summary,
        errors.into_iter().map(|(_, error)| error).collect(),
    )
}

/// Summarizes a single file.
fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut summary = Summary::default();
    add_reader(&mut summary, BufReader::new(File::open(path)?), filter)?;
    Ok(summary)
}

/// Adds every line read from `reader` to `summary`, one line at a time so
/// that large files need not fit in memory.
///
/// Bytes that are not valid UTF-8 are replaced with U+FFFD rather than
/// failing the whole file.
fn add_reader(summary: &mut Summary, mut reader: impl BufRead, filter: &Filter) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        summary.add_line_filtered(&String::from_utf8_lossy(&line), filter);
    }
}

/// Formats `summary` as plain text, one `name: count` pair per line.
pub fn format_text(summary: &Summary) -> String {
    let mut out = format!(
        "total: {}\nmalformed: {}\n",
        summary.records(),
        summary.malformed()
    );
    for level in Level::ALL {
        out += &format!("{}: {}\n", level_key(level), summary.count(level));
    }
    out
}

/// Formats `summary` as a single line of JSON, followed by a newline.
pub fn format_json(summary: &Summary) -> String {
    let mut out = format!(
        "{{\"total\":{},\"malformed\":{}",
        summary.records(),
        summary.malformed()
    );
    for level in Level::ALL {
        out += &format!(",\"{}\":{}", level_key(level), summary.count(level));
    }
    out += "}\n";
    out
}

/// Returns the lowercase name used for `level` in the output.
fn level_key(level: Level) -> String {
    level.as_str().to_ascii_lowercase()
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
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    fn files(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn files_only() {
        assert_eq!(
            options(&["a.log", "b.log"]),
            Options {
                files: files(&["a.log", "b.log"]),
                ..Options::default()
            },
        );
    }

    #[test]
    fn all_flags() {
        assert_eq!(
            options(&["--min-level", "WARN", "--target", "http", "--json", "a.log"]),
            Options {
                filter: Filter {
                    min_level: Some(Level::Warn),
                    target_prefix: Some("http".to_owned()),
                },
                json: true,
                files: files(&["a.log"]),
            },
        );
    }

    #[test]
    fn flags_may_follow_files() {
        let parsed = options(&["a.log", "--json", "b.log", "--target", "db"]);
        assert!(parsed.json);
        assert_eq!(parsed.filter.target_prefix.as_deref(), Some("db"));
        assert_eq!(parsed.files, files(&["a.log", "b.log"]));
    }

    #[test]
    fn values_may_be_given_with_equals() {
        let parsed = options(&["--min-level=error", "--target=", "a.log"]);
        assert_eq!(parsed.filter.min_level, Some(Level::Error));
        assert_eq!(parsed.filter.target_prefix.as_deref(), Some(""));
    }

    #[test]
    fn level_is_case_insensitive() {
        for value in ["warn", "WARN", "Warn", "wArN"] {
            assert_eq!(
                options(&["--min-level", value, "a.log"]).filter.min_level,
                Some(Level::Warn),
                "{value:?}",
            );
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let parsed = options(&["--min-level", "info", "--min-level", "error", "a.log"]);
        assert_eq!(parsed.filter.min_level, Some(Level::Error));
    }

    #[test]
    fn double_dash_ends_flags() {
        let parsed = options(&["--", "--json", "-x"]);
        assert!(!parsed.json);
        assert_eq!(parsed.files, files(&["--json", "-x"]));
    }

    #[test]
    fn lone_dash_is_a_file() {
        assert_eq!(options(&["-"]).files, files(&["-"]));
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_no_files() {
        assert_eq!(parse(&[]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--json"]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--"]), Err(UsageError::NoFiles));
    }

    #[test]
    fn rejects_unknown_flags() {
        for flag in ["--verbose", "-j", "--JSON", "--min_level", "--json-x"] {
            assert_eq!(
                parse(&[flag, "a.log"]),
                Err(UsageError::UnknownFlag(flag.to_owned())),
            );
        }
        assert_eq!(
            parse(&["--nope=1", "a.log"]),
            Err(UsageError::UnknownFlag("--nope=1".to_owned())),
        );
    }

    #[test]
    fn rejects_missing_values() {
        assert_eq!(
            parse(&["a.log", "--min-level"]),
            Err(UsageError::MissingValue("--min-level"))
        );
        assert_eq!(
            parse(&["a.log", "--target"]),
            Err(UsageError::MissingValue("--target"))
        );
        assert_eq!(
            parse(&["--target", "--json", "a.log"]),
            Err(UsageError::MissingValue("--target")),
        );
    }

    #[test]
    fn rejects_value_for_json() {
        assert_eq!(
            parse(&["--json=yes", "a.log"]),
            Err(UsageError::UnexpectedValue("--json"))
        );
    }

    #[test]
    fn rejects_unknown_level() {
        for level in ["FATAL", "warning", ""] {
            assert_eq!(
                parse(&["--min-level", level, "a.log"]),
                Err(UsageError::UnknownLevel(level.to_owned())),
            );
        }
    }

    fn sample_summary() -> Summary {
        Summary::from_text(
            "t DEBUG a: m\nt INFO a: m\nt INFO a: m\nt INFO b: m\n\
             t WARN a: m\nt ERROR a: m\nt ERROR b: m\nbroken\n",
        )
    }

    #[test]
    fn text_output_format() {
        assert_eq!(
            format_text(&sample_summary()),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
        );
    }

    #[test]
    fn json_output_format() {
        assert_eq!(
            format_json(&sample_summary()),
            "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
        );
    }

    #[test]
    fn add_reader_handles_invalid_utf8_and_missing_final_newline() {
        let mut summary = Summary::default();
        let input: &[u8] = b"t INFO a: caf\xe9\n\nt WARN a: last";
        add_reader(&mut summary, input, &Filter::default()).unwrap();
        assert_eq!(summary.count(Level::Info), 1);
        assert_eq!(summary.count(Level::Warn), 1);
        assert_eq!(summary.malformed(), 0);
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run([OsString::from("--bogus")], &mut stdout, &mut stderr);
        assert_eq!(code, EXIT_USAGE);
        assert!(stdout.is_empty());
        let stderr = String::from_utf8(stderr).unwrap();
        assert_eq!(
            stderr,
            format!("logsum: unknown flag \"--bogus\"\n{USAGE}\n")
        );
    }

    /// Writes numbered log files to a fresh directory and returns their
    /// paths along with the summary of all of them read one after another.
    fn write_logs(dir_name: &str, count: usize) -> (Vec<PathBuf>, Summary) {
        let dir = std::env::temp_dir().join(format!("logsum-{dir_name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = Vec::new();
        let mut expected = Summary::default();
        for i in 0..count {
            let level = Level::ALL[i % Level::ALL.len()];
            let mut text = String::new();
            for j in 0..=i {
                text += &format!("t {level} target{}: line {j}\n", j % 3);
            }
            text += "malformed\n";
            let path = dir.join(format!("{i}.log"));
            std::fs::write(&path, &text).unwrap();
            expected.add_text(&text);
            paths.push(path);
        }
        (paths, expected)
    }

    #[test]
    fn parallel_result_matches_sequential_for_any_thread_count() {
        let (paths, expected) = write_logs("threads", 23);
        for threads in [1, 2, 3, 8, 64] {
            let (summary, errors) =
                summarize_files_with_threads(&paths, &Filter::default(), threads);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(summary, expected, "threads = {threads}");
        }
    }

    #[test]
    fn errors_are_reported_in_command_line_order() {
        let (mut paths, expected) = write_logs("errors", 10);
        let missing: Vec<PathBuf> = (0..5)
            .map(|i| PathBuf::from(format!("/nonexistent/logsum/{i}.log")))
            .collect();
        for (i, path) in missing.iter().enumerate() {
            paths.insert(i * 3, path.clone());
        }
        for threads in [1, 4, 16] {
            let (summary, errors) =
                summarize_files_with_threads(&paths, &Filter::default(), threads);
            assert_eq!(summary, expected, "threads = {threads}");
            let error_paths: Vec<_> = errors.iter().map(|e| e.path.clone()).collect();
            assert_eq!(error_paths, missing, "threads = {threads}");
        }
    }

    #[test]
    fn filter_applies_to_every_file() {
        let (paths, _) = write_logs("filter", 10);
        let filter = Filter {
            min_level: Some(Level::Error),
            ..Filter::default()
        };
        let (summary, _) = summarize_files_with_threads(&paths, &filter, 4);
        // Files 4 and 9 are ERROR files with 5 and 10 records; all 10 files
        // have one malformed line.
        assert_eq!(summary.records(), 15);
        assert_eq!(summary.count(Level::Error), 15);
        assert_eq!(summary.malformed(), 10);
    }

    #[test]
    fn no_files_gives_empty_summary() {
        let (summary, errors) = summarize_files_with_threads(&[], &Filter::default(), 4);
        assert_eq!(summary, Summary::default());
        assert!(errors.is_empty());
    }

    #[test]
    fn file_error_message() {
        let error = FileError {
            path: PathBuf::from("a.log"),
            error: io::Error::new(io::ErrorKind::NotFound, "gone"),
        };
        assert_eq!(error.to_string(), "cannot read a.log: gone");
    }
}
