//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`], which parses arguments,
//! summarizes the given files and writes the report. Keeping the logic here
//! lets it be tested without spawning a process.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

Counts the records in each FILE per level, plus the number of malformed
lines. Blank lines are ignored.

options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN or ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the counts as a single line of JSON
  -h, --help         print this help and exit
  --                 treat all following arguments as files

Malformed lines are always counted, whatever the filters.

exit status: 0 on success, 1 if a file cannot be read, 2 on bad usage.
";

/// How a [`run`] of the command-line tool ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Exit {
    /// The report was written. Exit code 0.
    Success,
    /// An input file could not be read or the report could not be written.
    /// Exit code 1.
    Failure,
    /// The arguments were invalid. Exit code 2.
    Usage,
}

impl Exit {
    /// Returns the process exit code for this outcome.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Success => 0,
            Self::Failure => 1,
            Self::Usage => 2,
        }
    }
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit.code())
    }
}

/// Runs the command-line tool.
///
/// `args` are the command-line arguments *without* the program name. The
/// report goes to `stdout`; usage and error messages go to `stderr`.
///
/// # Examples
///
/// ```
/// use logsum::cli::{Exit, run};
///
/// let mut stdout = Vec::new();
/// let mut stderr = Vec::new();
/// let exit = run(["--min-level", "fatal", "app.log"], &mut stdout, &mut stderr);
/// assert_eq!(exit, Exit::Usage);
/// assert!(stdout.is_empty());
/// assert!(String::from_utf8(stderr).unwrap().contains("unknown level"));
/// ```
pub fn run<I>(args: I, stdout: &mut impl Write, stderr: &mut impl Write) -> Exit
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    // Failures to write to stderr are ignored: there is nowhere left to
    // report them.
    let options = match parse_args(args.into_iter().map(Into::into)) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match stdout.write_all(HELP.as_bytes()) {
                Ok(()) => Exit::Success,
                Err(e) => {
                    let _ = writeln!(stderr, "logsum: cannot write output: {e}");
                    Exit::Failure
                }
            };
        }
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}\n{USAGE}");
            return Exit::Usage;
        }
    };

    let mut summary = Summary::new();
    for path in &options.files {
        if let Err(e) = summarize_file(&mut summary, path, &options.filter) {
            let _ = writeln!(stderr, "logsum: {}: {e}", path.display());
            return Exit::Failure;
        }
    }

    let written = if options.json {
        writeln!(stdout, "{}", summary.to_json())
    } else {
        write!(stdout, "{summary}")
    };
    match written.and_then(|()| stdout.flush()) {
        Ok(()) => Exit::Success,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {e}");
            Exit::Failure
        }
    }
}

fn summarize_file(summary: &mut Summary, path: &PathBuf, filter: &Filter) -> io::Result<()> {
    let file = File::open(path)?;
    summary.add_reader(BufReader::new(file), filter)
}

/// What the arguments ask the tool to do.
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

/// An invalid command line.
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
        if only_files || !is_option(&arg) {
            files.push(PathBuf::from(arg));
            continue;
        }
        if arg == "--" {
            only_files = true;
            continue;
        }

        let Some(arg) = arg.to_str() else {
            return Err(UsageError(format!(
                "unknown option '{}'",
                arg.to_string_lossy()
            )));
        };
        // Long options also accept their value as `--name=value`.
        let (name, inline_value) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg, None),
        };

        match name {
            "--min-level" => {
                let value = option_value(name, inline_value, &mut args)?;
                let level = Level::from_name_ignore_case(&value).ok_or_else(|| {
                    UsageError(format!(
                        "unknown level '{value}' for --min-level \
                         (expected TRACE, DEBUG, INFO, WARN or ERROR)"
                    ))
                })?;
                filter = filter.with_min_level(level);
            }
            "--target" => {
                let value = option_value(name, inline_value, &mut args)?;
                filter = filter.with_target_prefix(value);
            }
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError("option --json does not take a value".to_owned()));
                }
                json = true;
            }
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            _ => return Err(UsageError(format!("unknown option '{arg}'"))),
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

/// Returns `true` for arguments that look like options. A lone `-` is
/// treated as a file name.
fn is_option(arg: &OsStr) -> bool {
    let bytes = arg.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// Returns the value of option `name`, either given inline (`--name=value`)
/// or as the next argument.
fn option_value(
    name: &str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    let value = args
        .next()
        .ok_or_else(|| UsageError(format!("option {name} requires a value")))?;
    value
        .into_string()
        .map_err(|_| UsageError(format!("the value of {name} must be valid UTF-8")))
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
            other => panic!("{args:?} should parse to options, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse(args) {
            Err(e) => e.to_string(),
            Ok(command) => panic!("{args:?} should be a usage error, got {command:?}"),
        }
    }

    #[test]
    fn files_only() {
        let options = options(&["a.log", "b.log"]);
        assert_eq!(options.filter, Filter::new());
        assert!(!options.json);
        assert_eq!(options.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
    }

    #[test]
    fn all_options() {
        let options = options(&["--min-level", "WARN", "--target", "http", "--json", "a.log"]);
        assert_eq!(
            options.filter,
            Filter::new()
                .with_min_level(Level::Warn)
                .with_target_prefix("http")
        );
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("a.log")]);
    }

    #[test]
    fn options_may_follow_files() {
        let options = options(&["a.log", "--json", "b.log", "--min-level", "error"]);
        assert!(options.json);
        assert_eq!(options.filter.min_level(), Some(Level::Error));
        assert_eq!(options.files.len(), 2);
    }

    #[test]
    fn min_level_is_case_insensitive() {
        for (value, level) in [("warn", Level::Warn), ("Info", Level::Info), ("TRACE", Level::Trace)] {
            assert_eq!(options(&["--min-level", value, "f"]).filter.min_level(), Some(level));
        }
    }

    #[test]
    fn inline_values() {
        let options = options(&["--min-level=debug", "--target=db", "f"]);
        assert_eq!(options.filter.min_level(), Some(Level::Debug));
        assert_eq!(options.filter.target_prefix(), Some("db"));
    }

    #[test]
    fn later_options_override_earlier_ones() {
        let options = options(&["--min-level", "error", "--min-level", "info", "f"]);
        assert_eq!(options.filter.min_level(), Some(Level::Info));
    }

    #[test]
    fn double_dash_ends_options() {
        let options = options(&["--json", "--", "--target", "-x"]);
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("--target"), PathBuf::from("-x")]);
    }

    #[test]
    fn lone_dash_is_a_file() {
        assert_eq!(options(&["-"]).files, [PathBuf::from("-")]);
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["-h"]), Ok(Command::Help));
        assert_eq!(parse(&["a.log", "--help"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        let cases: &[(&[&str], &str)] = &[
            (&[], "no input files"),
            (&["--json"], "no input files"),
            (&["--", "--json"][..1], "no input files"),
            (&["--verbose", "f"], "unknown option '--verbose'"),
            (&["-j", "f"], "unknown option '-j'"),
            (&["--help=yes"], "unknown option '--help=yes'"),
            (&["--json=true", "f"], "option --json does not take a value"),
            (&["f", "--min-level"], "option --min-level requires a value"),
            (&["f", "--target"], "option --target requires a value"),
            (
                &["--min-level", "fatal", "f"],
                "unknown level 'fatal' for --min-level (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            ),
            (
                &["--min-level=", "f"],
                "unknown level '' for --min-level (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            ),
        ];
        for &(args, expected) in cases {
            assert_eq!(usage_error(args), expected, "{args:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;

        let bad = || OsString::from_vec(vec![b'f', 0xff]);
        // Non-UTF-8 file names are fine.
        let Ok(Command::Summarize(options)) = parse_args([bad()]) else {
            panic!("non-UTF-8 file name should be accepted");
        };
        assert_eq!(options.files, [PathBuf::from(bad())]);

        let err = parse_args([OsString::from("--target"), bad(), OsString::from("f")]).unwrap_err();
        assert_eq!(err.to_string(), "the value of --target must be valid UTF-8");
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit = run(Vec::<OsString>::new(), &mut stdout, &mut stderr);
        assert_eq!(exit, Exit::Usage);
        assert_eq!(exit.code(), 2);
        assert!(stdout.is_empty());
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            format!("logsum: no input files\n{USAGE}\n")
        );
    }

    #[test]
    fn run_prints_help_on_stdout() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        assert_eq!(run(["--help"], &mut stdout, &mut stderr), Exit::Success);
        assert_eq!(String::from_utf8(stdout).unwrap(), HELP);
        assert!(stderr.is_empty());
    }

    #[test]
    fn run_reports_unreadable_files() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit = run(["/nonexistent/logsum-test.log"], &mut stdout, &mut stderr);
        assert_eq!(exit, Exit::Failure);
        assert_eq!(exit.code(), 1);
        assert!(stdout.is_empty());
        let stderr = String::from_utf8(stderr).unwrap();
        assert!(stderr.starts_with("logsum: /nonexistent/logsum-test.log: "), "{stderr}");
    }

    #[test]
    fn exit_codes() {
        assert_eq!(Exit::Success.code(), 0);
        assert_eq!(Exit::Failure.code(), 1);
        assert_eq!(Exit::Usage.code(), 2);
    }
}
