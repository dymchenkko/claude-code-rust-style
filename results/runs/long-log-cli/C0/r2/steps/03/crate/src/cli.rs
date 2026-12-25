//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`]; argument parsing lives in
//! [`parse_args`] so both can be tested without spawning a process.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::{Filter, Level, Summary};

/// One-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help and exit

Use '-' as FILE to read standard input, and '--' before file names that
start with '-'. Malformed lines are always counted, whatever the filters.
";

/// Exit status for success.
pub const EXIT_OK: u8 = 0;
/// Exit status when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit status for bad usage.
pub const EXIT_USAGE: u8 = 2;

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the help text.
    Help,
    /// Summarize files.
    Run(Options),
}

/// Options for summarizing files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub filter: Filter,
    pub json: bool,
    /// Files to read, in order; `-` means standard input. Never empty.
    pub files: Vec<PathBuf>,
}

/// A problem with the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

fn is_flag(arg: &OsStr) -> bool {
    let bytes = arg.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// Parses the arguments that follow the program name.
///
/// Flags may appear anywhere, and values may be given as `--flag VALUE` or
/// `--flag=VALUE`. If a flag is repeated, the last value wins. Everything
/// after `--` is a file name.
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
        if !is_flag(&arg) {
            files.push(PathBuf::from(arg));
            continue;
        }
        let Some(arg) = arg.to_str() else {
            return Err(UsageError(format!(
                "unknown flag '{}'",
                arg.to_string_lossy()
            )));
        };
        if arg == "--" {
            files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        let (name, inline_value) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (arg, None),
        };
        // Fetches the flag's value, from `--flag=VALUE` or the next argument.
        // A following flag is not taken as the value, so `--target --json`
        // reports the missing value instead of filtering on "--json".
        let mut value = || -> Result<String, UsageError> {
            if let Some(v) = inline_value.clone() {
                return Ok(v);
            }
            match args.next() {
                Some(next) if !is_flag(&next) => next.into_string().map_err(|next| {
                    UsageError(format!(
                        "value for {name} is not valid UTF-8: '{}'",
                        next.to_string_lossy()
                    ))
                }),
                _ => Err(UsageError(format!("{name} requires a value"))),
            }
        };
        match name {
            "--min-level" => {
                let v = value()?;
                let level = Level::parse_ignore_case(&v).map_err(|e| UsageError(e.to_string()))?;
                filter.min_level = Some(level);
            }
            "--target" => filter.target_prefix = Some(value()?),
            "--json" | "-h" | "--help" if inline_value.is_some() => {
                return Err(UsageError(format!("{name} does not take a value")));
            }
            "--json" => json = true,
            "-h" | "--help" => return Ok(Command::Help),
            _ => return Err(UsageError(format!("unknown flag '{arg}'"))),
        }
    }

    if files.is_empty() {
        return Err(UsageError("no input files".to_owned()));
    }
    Ok(Command::Run(Options {
        filter,
        json,
        files,
    }))
}

/// Summarizes every file in `options` and returns the combined summary.
///
/// Stops at the first file that cannot be read; the error names the file.
pub fn summarize(options: &Options) -> io::Result<Summary> {
    let mut summary = Summary::new();
    for path in &options.files {
        let result = if path.as_os_str() == "-" {
            summary.add_reader(io::stdin().lock(), &options.filter)
        } else {
            File::open(path)
                .and_then(|file| summary.add_reader(BufReader::new(file), &options.filter))
        };
        result.map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    }
    Ok(summary)
}

/// Runs `logsum` with the given arguments (excluding the program name),
/// writing to `stdout` and `stderr`, and returns the process exit status.
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let options = match parse_args(args) {
        Ok(Command::Run(options)) => options,
        Ok(Command::Help) => {
            return match stdout.write_all(HELP.as_bytes()) {
                Ok(()) => EXIT_OK,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(e) => {
            let _ = writeln!(
                stderr,
                "logsum: {e}\n{USAGE}\nTry 'logsum --help' for more information."
            );
            return EXIT_USAGE;
        }
    };

    let summary = match summarize(&options) {
        Ok(summary) => summary,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}");
            return EXIT_FAILURE;
        }
    };

    let output = if options.json {
        summary.to_json() + "\n"
    } else {
        summary.to_text()
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_OK,
        // The reader went away (e.g. `logsum ... | head -1`); nothing to report.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => EXIT_FAILURE,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: error writing output: {e}");
            EXIT_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().copied())
    }

    fn options(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Run(options)) => options,
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse(args) {
            Err(UsageError(msg)) => msg,
            other => panic!("expected usage error for {args:?}, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let o = options(&["a.log", "b.log"]);
        assert_eq!(o.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
        assert_eq!(o.filter, Filter::default());
        assert!(!o.json);
    }

    #[test]
    fn all_flags_in_any_position() {
        let o = options(&[
            "a.log",
            "--json",
            "--min-level",
            "warn",
            "b.log",
            "--target",
            "db",
        ]);
        assert_eq!(o.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
        assert!(o.json);
        assert_eq!(o.filter.min_level, Some(Level::Warn));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("db"));
    }

    #[test]
    fn equals_form() {
        let o = options(&["--min-level=ERROR", "--target=http.", "a.log"]);
        assert_eq!(o.filter.min_level, Some(Level::Error));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("http."));
    }

    #[test]
    fn min_level_is_case_insensitive() {
        for v in ["warn", "WARN", "Warn", "wArN"] {
            assert_eq!(
                options(&["--min-level", v, "f"]).filter.min_level,
                Some(Level::Warn)
            );
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let o = options(&["--min-level", "info", "--min-level", "error", "f"]);
        assert_eq!(o.filter.min_level, Some(Level::Error));
    }

    #[test]
    fn double_dash_ends_flags_and_dash_is_a_file() {
        let o = options(&["-", "--", "--json", "-x"]);
        assert!(!o.json);
        assert_eq!(
            o.files,
            [
                PathBuf::from("-"),
                PathBuf::from("--json"),
                PathBuf::from("-x")
            ]
        );
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn no_files_is_an_error() {
        assert_eq!(usage_error(&[]), "no input files");
        assert_eq!(usage_error(&["--json"]), "no input files");
        assert_eq!(usage_error(&["--"]), "no input files");
    }

    #[test]
    fn unknown_flag_is_an_error() {
        assert_eq!(usage_error(&["--verbose", "f"]), "unknown flag '--verbose'");
        assert_eq!(usage_error(&["-j", "f"]), "unknown flag '-j'");
        assert_eq!(
            usage_error(&["--json=yes", "f"]),
            "--json does not take a value"
        );
    }

    #[test]
    fn missing_value_is_an_error() {
        assert_eq!(
            usage_error(&["f", "--min-level"]),
            "--min-level requires a value"
        );
        assert_eq!(usage_error(&["f", "--target"]), "--target requires a value");
        assert_eq!(
            usage_error(&["--target", "--json", "f"]),
            "--target requires a value"
        );
    }

    #[test]
    fn unknown_level_is_an_error() {
        let msg = usage_error(&["--min-level", "fatal", "f"]);
        assert!(msg.contains("unknown level \"fatal\""), "{msg}");
        assert!(usage_error(&["--min-level=", "f"]).contains("unknown level"));
    }

    #[test]
    fn run_reports_usage_errors_on_stderr_with_status_2() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run(["--bogus", "f"], &mut out, &mut err);
        assert_eq!(status, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.starts_with("logsum: unknown flag '--bogus'\n"), "{err}");
        assert!(err.contains(USAGE), "{err}");
    }

    #[test]
    fn run_reports_unreadable_files_with_status_1() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run(["/nonexistent/logsum-test.log"], &mut out, &mut err);
        assert_eq!(status, EXIT_FAILURE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.starts_with("logsum: /nonexistent/logsum-test.log: "),
            "{err}"
        );
    }

    #[test]
    fn run_prints_help_to_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--help"], &mut out, &mut err), EXIT_OK);
        assert!(String::from_utf8(out).unwrap().contains(USAGE));
        assert!(err.is_empty());
    }
}
