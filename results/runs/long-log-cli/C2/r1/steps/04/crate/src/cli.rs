//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`]; everything else lives here so
//! that it can be tested without spawning processes.

use std::backtrace::Backtrace;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;

use crate::files::summarize_files;
use crate::filter::Filter;
use crate::level::Level;

/// One-line usage synopsis, printed on bad usage and for `--help`.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN or ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.";

/// The parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
    help: bool,
}

impl Args {
    /// Parses command-line arguments, excluding the program name.
    ///
    /// Flag values may be given as a separate argument (`--target db`) or
    /// inline (`--target=db`). Arguments after `--` are always file names.
    ///
    /// # Errors
    ///
    /// Returns a usage error for an unknown or repeated flag, a flag missing
    /// its value, an unknown level, a non-UTF-8 flag value, or no files.
    pub fn parse(args: impl IntoIterator<Item = impl Into<OsString>>) -> Result<Self, CliError> {
        let mut args = args.into_iter().map(Into::into);
        let mut min_level = None;
        let mut target = None;
        let mut json = false;
        let mut files = Vec::new();

        while let Some(arg) = args.next() {
            let Some(text) = arg.to_str() else {
                // Not UTF-8, so it cannot be a flag.
                files.push(PathBuf::from(arg));
                continue;
            };
            if text == "--" {
                files.extend(args.by_ref().map(PathBuf::from));
                break;
            }
            if text == "-" || !text.starts_with('-') {
                files.push(PathBuf::from(arg));
                continue;
            }
            let (flag, inline_value) = match text.split_once('=') {
                Some((flag, value)) => (flag, Some(value.to_owned())),
                None => (text, None),
            };
            match flag {
                "-h" | "--help" if inline_value.is_none() => {
                    return Ok(Self {
                        filter: Filter::new(),
                        json: false,
                        files: Vec::new(),
                        help: true,
                    });
                }
                "--json" if inline_value.is_none() => {
                    if json {
                        return Err(CliError::usage("--json given more than once"));
                    }
                    json = true;
                }
                "--min-level" => {
                    let value = flag_value(flag, inline_value, &mut args)?;
                    let level = value
                        .to_ascii_uppercase()
                        .parse::<Level>()
                        .map_err(|_unknown| {
                            CliError::usage(format!(
                                "--min-level: unknown level {value:?}, expected one of TRACE, DEBUG, INFO, WARN or ERROR"
                            ))
                        })?;
                    set_once(&mut min_level, flag, level)?;
                }
                "--target" => {
                    let value = flag_value(flag, inline_value, &mut args)?;
                    set_once(&mut target, flag, value)?;
                }
                _ => return Err(CliError::usage(format!("unknown flag '{text}'"))),
            }
        }

        if files.is_empty() {
            return Err(CliError::usage("no input files"));
        }
        let mut filter = Filter::new();
        if let Some(level) = min_level {
            filter = filter.with_min_level(level);
        }
        if let Some(prefix) = target {
            filter = filter.with_target_prefix(prefix);
        }
        Ok(Self {
            filter,
            json,
            files,
            help: false,
        })
    }

    /// Returns the filter selected by `--min-level` and `--target`.
    #[must_use]
    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Returns `true` if `--json` was given.
    #[must_use]
    pub fn json(&self) -> bool {
        self.json
    }

    /// Returns the input files, in command-line order.
    #[must_use]
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Returns `true` if help was requested; other arguments are then ignored.
    #[must_use]
    pub fn help(&self) -> bool {
        self.help
    }
}

/// Takes a flag's value, either inline (`--flag=value`) or from the next argument.
fn flag_value(
    flag: &str,
    inline_value: Option<String>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, CliError> {
    let value = match inline_value {
        Some(value) => value,
        None => args
            .next()
            .ok_or_else(|| CliError::usage(format!("{flag} requires a value")))?
            .into_string()
            .map_err(|_not_utf8| CliError::usage(format!("{flag}: value is not valid UTF-8")))?,
    };
    Ok(value)
}

fn set_once<T>(slot: &mut Option<T>, flag: &str, value: T) -> Result<(), CliError> {
    if slot.replace(value).is_some() {
        return Err(CliError::usage(format!("{flag} given more than once")));
    }
    Ok(())
}

/// Exit code for success.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when some input file could not be read, or output could not be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for bad usage.
pub const EXIT_USAGE: u8 = 2;

/// Runs `logsum` with the given arguments (excluding the program name) and
/// returns the process exit code.
///
/// Summarizes all files in parallel and writes the combined summary to
/// `stdout`, as text or as JSON. Every file that cannot be read is reported
/// on `stderr` as `logsum: cannot read <path>: <reason>`; the summary of the
/// remaining files is still written, and the exit code is then
/// [`EXIT_FAILURE`]. Usage errors are written to `stderr` and give
/// [`EXIT_USAGE`].
pub fn run(
    args: impl IntoIterator<Item = impl Into<OsString>>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> u8 {
    let args = match Args::parse(args) {
        Ok(args) => args,
        Err(e) => return report(stderr, &e, e.exit_code()),
    };
    if args.help() {
        return finish(stdout, stderr, &format!("{USAGE}\n\n{HELP}"), EXIT_SUCCESS);
    }

    let (summary, file_errors) = summarize_files(args.files(), args.filter());
    let mut code = EXIT_SUCCESS;
    for e in &file_errors {
        code = report(stderr, e, EXIT_FAILURE);
    }
    let output = if args.json() {
        summary.to_json()
    } else {
        summary.to_string()
    };
    finish(stdout, stderr, &output, code)
}

/// Writes `output` and a newline to `stdout`, returning `code` on success.
fn finish(stdout: &mut impl Write, stderr: &mut impl Write, output: &str, code: u8) -> u8 {
    match writeln!(stdout, "{output}").and_then(|()| stdout.flush()) {
        Ok(()) => code,
        Err(e) => report(stderr, &CliError::write(e), EXIT_FAILURE),
    }
}

/// Writes `logsum: <error>` to `stderr` and returns `code`.
fn report(stderr: &mut impl Write, error: &dyn fmt::Display, code: u8) -> u8 {
    // If stderr itself is gone there is nowhere left to complain to.
    let _ = writeln!(stderr, "logsum: {error}");
    code
}

/// A command-line or output error that stops `logsum`.
///
/// Unreadable input files are not `CliError`s; see [`FileError`](crate::FileError).
/// Its [`Display`](fmt::Display) output is the message to show the user. For
/// usage errors it includes the usage synopsis on a second line.
#[derive(Debug)]
pub struct CliError {
    kind: CliErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum CliErrorKind {
    Usage(String),
    Write(io::Error),
}

impl CliError {
    fn new(kind: CliErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    fn usage(message: impl Into<String>) -> Self {
        Self::new(CliErrorKind::Usage(message.into()))
    }

    fn write(error: io::Error) -> Self {
        Self::new(CliErrorKind::Write(error))
    }

    /// Returns `true` if the command line was invalid.
    #[must_use]
    pub fn is_usage(&self) -> bool {
        matches!(self.kind, CliErrorKind::Usage(_))
    }

    /// Returns `true` if the summary could not be written.
    #[must_use]
    pub fn is_write(&self) -> bool {
        matches!(self.kind, CliErrorKind::Write(_))
    }

    /// Returns the process exit code: [`EXIT_USAGE`] for bad usage, [`EXIT_FAILURE`] otherwise.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        if self.is_usage() {
            EXIT_USAGE
        } else {
            EXIT_FAILURE
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            CliErrorKind::Usage(message) => write!(f, "{message}\n{USAGE}"),
            CliErrorKind::Write(e) => write!(f, "cannot write output: {e}"),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            CliErrorKind::Usage(_) => None,
            CliErrorKind::Write(e) => Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, CliError> {
        Args::parse(args.iter().copied())
    }

    fn usage_error(args: &[&str]) -> String {
        let err = parse(args).expect_err("should be a usage error");
        assert!(err.is_usage(), "{err}");
        assert_eq!(err.exit_code(), 2);
        err.to_string()
    }

    #[test]
    fn parses_files_only() {
        let args = parse(&["a.log", "b.log"]).unwrap();
        assert_eq!(
            args.files(),
            [PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert_eq!(args.filter(), &Filter::new());
        assert!(!args.json());
        assert!(!args.help());
    }

    #[test]
    fn parses_all_flags_in_any_position() {
        let args = parse(&[
            "a.log",
            "--json",
            "--target",
            "db",
            "b.log",
            "--min-level",
            "WARN",
        ])
        .unwrap();
        assert_eq!(
            args.files(),
            [PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert!(args.json());
        assert_eq!(
            args.filter(),
            &Filter::new()
                .with_min_level(Level::Warn)
                .with_target_prefix("db")
        );
    }

    #[test]
    fn accepts_inline_values() {
        let args = parse(&["--min-level=error", "--target=http.", "a.log"]).unwrap();
        assert_eq!(args.filter().min_level(), Level::Error);
        assert_eq!(args.filter().target_prefix(), "http.");
    }

    #[test]
    fn min_level_is_case_insensitive() {
        for (input, level) in [
            ("trace", Level::Trace),
            ("Debug", Level::Debug),
            ("INFO", Level::Info),
            ("wArN", Level::Warn),
            ("error", Level::Error),
        ] {
            let args = parse(&["--min-level", input, "a.log"]).unwrap();
            assert_eq!(args.filter().min_level(), level, "{input}");
        }
    }

    #[test]
    fn double_dash_ends_flags() {
        let args = parse(&["--json", "--", "--target", "-"]).unwrap();
        assert_eq!(
            args.files(),
            [PathBuf::from("--target"), PathBuf::from("-")]
        );
    }

    #[test]
    fn help_is_not_an_error() {
        assert!(parse(&["--help"]).unwrap().help());
        assert!(parse(&["a.log", "-h", "--bogus"]).unwrap().help());
    }

    #[test]
    fn rejects_no_files() {
        assert!(usage_error(&[]).starts_with("no input files\nusage: logsum "));
        usage_error(&["--json"]);
    }

    #[test]
    fn rejects_unknown_flags() {
        assert!(usage_error(&["--verbose", "a.log"]).starts_with("unknown flag '--verbose'"));
        usage_error(&["-j", "a.log"]);
        usage_error(&["--json=yes", "a.log"]);
    }

    #[test]
    fn rejects_flags_missing_values() {
        assert!(usage_error(&["a.log", "--min-level"]).starts_with("--min-level requires a value"));
        assert!(usage_error(&["a.log", "--target"]).starts_with("--target requires a value"));
    }

    #[test]
    fn rejects_unknown_levels() {
        assert!(
            usage_error(&["--min-level", "fatal", "a.log"])
                .starts_with("--min-level: unknown level")
        );
        usage_error(&["--min-level=", "a.log"]);
        usage_error(&["--min-level", "warning", "a.log"]);
    }

    #[test]
    fn rejects_repeated_flags() {
        usage_error(&["--json", "--json", "a.log"]);
        usage_error(&["--target", "a", "--target", "b", "a.log"]);
        usage_error(&["--min-level", "info", "--min-level=warn", "a.log"]);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;
        let bad = || OsString::from_vec(vec![b'f', 0xFF]);

        let args = Args::parse([bad()]).unwrap();
        assert_eq!(args.files(), [PathBuf::from(bad())]);

        let err =
            Args::parse([OsString::from("--target"), bad(), OsString::from("a.log")]).unwrap_err();
        assert!(err.is_usage());
    }

    /// Runs `logsum`, returning (exit code, stdout, stderr).
    fn run_captured(args: &[&str]) -> (u8, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(args.iter().copied(), &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn run_prints_help_to_stdout() {
        let (code, out, err) = run_captured(&["--help"]);
        assert_eq!(code, EXIT_SUCCESS);
        assert!(out.starts_with(USAGE));
        assert_eq!(err, "");
    }

    #[test]
    fn run_reports_usage_errors() {
        let (code, out, err) = run_captured(&["--bogus", "a.log"]);
        assert_eq!(code, EXIT_USAGE);
        assert_eq!(out, "");
        assert_eq!(err, format!("logsum: unknown flag '--bogus'\n{USAGE}\n"));
    }

    #[test]
    fn run_reports_missing_files_and_still_prints_summary() {
        let (code, out, err) = run_captured(&["/definitely/not/here.log", "--json"]);
        assert_eq!(code, EXIT_FAILURE);
        assert_eq!(
            out,
            "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
        );
        assert!(
            err.starts_with("logsum: cannot read /definitely/not/here.log: "),
            "{err}"
        );
        assert_eq!(err.lines().count(), 1);
    }

    #[test]
    fn run_reports_write_errors() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut err = Vec::new();
        assert_eq!(run(["--help"], &mut Closed, &mut err), EXIT_FAILURE);
        assert!(
            String::from_utf8(err)
                .unwrap()
                .starts_with("logsum: cannot write output: ")
        );
    }

    #[test]
    fn cli_error_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<CliError>();
        assert_send_sync::<Args>();
    }
}
