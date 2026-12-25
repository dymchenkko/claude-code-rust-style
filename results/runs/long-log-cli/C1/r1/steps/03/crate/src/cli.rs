//! Command-line handling for the `logsum` binary.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::PathBuf;

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// One-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Full help text, printed for `--help`.
pub const HELP: &str = "\
usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

Summarize application log files.

options:
  --min-level LEVEL  count only records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    count only records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.
";

/// What the command line asks the program to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print [`HELP`] and exit successfully.
    Help,
    /// Summarize files.
    Summarize(Options),
}

/// Options for summarizing files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of the text report.
    pub json: bool,
    /// The files to summarize, in order; never empty.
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

impl Error for UsageError {}

/// Parses command-line arguments, excluding the program name.
///
/// Flags and files may appear in any order. A flag's value may be given as
/// the next argument (`--target db`) or after `=` (`--target=db`). If a flag
/// is repeated, the last value wins. Everything after `--` is a file, and a
/// lone `-` is treated as a file name.
///
/// # Errors
///
/// Returns a [`UsageError`] for an unknown flag, a flag missing its value,
/// an unknown level, a non-UTF-8 flag value, or when no files are given.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let mut filter = Filter::default();
    let mut json = false;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        let Some(arg_str) = arg.to_str() else {
            // Not UTF-8, so it cannot be one of our flags.
            files.push(PathBuf::from(arg));
            continue;
        };
        if arg_str == "--" {
            files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        if !arg_str.starts_with('-') || arg_str == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }

        let (flag, inline_value) = match arg_str.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg_str, None),
        };
        match flag {
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--json" if inline_value.is_none() => json = true,
            "--min-level" => {
                let value = flag_value(flag, inline_value, &mut args)?;
                let level = Level::parse_ignore_case(&value)
                    .map_err(|err| UsageError(format!("--min-level: {err}")))?;
                filter.min_level = Some(level);
            }
            "--target" => {
                filter.target_prefix = Some(flag_value(flag, inline_value, &mut args)?);
            }
            "-h" | "--help" | "--json" => {
                return Err(UsageError(format!("{flag} does not take a value")));
            }
            _ => return Err(UsageError(format!("unknown option {flag:?}"))),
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

/// Returns the value for `flag`, taken from `--flag=value` if present,
/// otherwise from the next argument.
fn flag_value(
    flag: &str,
    inline_value: Option<String>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value);
    }
    let value = args
        .next()
        .ok_or_else(|| UsageError(format!("{flag} requires a value")))?;
    value
        .into_string()
        .map_err(|_| UsageError(format!("{flag}: value is not valid UTF-8")))
}

/// An I/O error while reading one of the input files.
#[derive(Debug)]
pub struct FileError {
    /// The file that could not be read.
    pub path: PathBuf,
    /// The underlying error.
    pub source: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// Summarizes `options.files` with `options.filter`, combining all files
/// into one summary.
///
/// # Errors
///
/// Returns a [`FileError`] for the first file that cannot be opened or
/// read; no summary is produced in that case.
pub fn summarize_files(options: &Options) -> Result<Summary, FileError> {
    let mut total = Summary::new();
    for path in &options.files {
        let mut summary = Summary::new();
        File::open(path)
            .and_then(|file| summary.add_reader(BufReader::new(file), &options.filter))
            .map_err(|source| FileError {
                path: path.clone(),
                source,
            })?;
        total.merge(&summary);
    }
    Ok(total)
}

/// Formats `summary` as the program's output: the text report, or a JSON
/// line, each ending in a newline.
#[must_use]
pub fn render(summary: &Summary, json: bool) -> String {
    if json {
        summary.to_json() + "\n"
    } else {
        summary.to_text_report()
    }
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
            other => panic!("unexpected result for {args:?}: {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse(args) {
            Err(err) => err.to_string(),
            other => panic!("expected a usage error for {args:?}, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        assert_eq!(
            options(&["a.log", "b.log"]),
            Options {
                filter: Filter::default(),
                json: false,
                files: vec!["a.log".into(), "b.log".into()],
            }
        );
    }

    #[test]
    fn all_flags_in_any_order() {
        let options = options(&[
            "a.log",
            "--json",
            "--target",
            "http",
            "b.log",
            "--min-level",
            "WARN",
        ]);
        assert_eq!(
            options,
            Options {
                filter: Filter {
                    min_level: Some(Level::Warn),
                    target_prefix: Some("http".to_owned()),
                },
                json: true,
                files: vec!["a.log".into(), "b.log".into()],
            }
        );
    }

    #[test]
    fn min_level_is_case_insensitive() {
        for value in ["warn", "Warn", "WARN"] {
            assert_eq!(
                options(&["--min-level", value, "f"]).filter.min_level,
                Some(Level::Warn)
            );
        }
    }

    #[test]
    fn values_may_follow_equals_sign() {
        let options = options(&["--min-level=error", "--target=db.pool", "f"]);
        assert_eq!(options.filter.min_level, Some(Level::Error));
        assert_eq!(options.filter.target_prefix.as_deref(), Some("db.pool"));
    }

    #[test]
    fn value_may_start_with_dash() {
        let options = options(&["--target", "-weird", "f"]);
        assert_eq!(options.filter.target_prefix.as_deref(), Some("-weird"));
    }

    #[test]
    fn last_repeated_flag_wins() {
        let options = options(&["--min-level", "info", "--min-level", "error", "f"]);
        assert_eq!(options.filter.min_level, Some(Level::Error));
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
    fn lone_dash_is_a_file() {
        assert_eq!(options(&["-"]).files, [PathBuf::from("-")]);
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["f", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn no_files_is_an_error() {
        assert_eq!(usage_error(&[]), "no input files");
        assert_eq!(usage_error(&["--json"]), "no input files");
    }

    #[test]
    fn unknown_flags_are_errors() {
        assert_eq!(
            usage_error(&["--verbose", "f"]),
            "unknown option \"--verbose\""
        );
        assert_eq!(usage_error(&["-j", "f"]), "unknown option \"-j\"");
        assert_eq!(
            usage_error(&["--bogus=1", "f"]),
            "unknown option \"--bogus\""
        );
    }

    #[test]
    fn missing_values_are_errors() {
        assert_eq!(
            usage_error(&["f", "--min-level"]),
            "--min-level requires a value"
        );
        assert_eq!(usage_error(&["f", "--target"]), "--target requires a value");
    }

    #[test]
    fn unknown_level_is_an_error() {
        assert_eq!(
            usage_error(&["--min-level", "fatal", "f"]),
            "--min-level: unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert!(usage_error(&["--min-level=", "f"]).starts_with("--min-level: unknown level"));
    }

    #[test]
    fn value_on_boolean_flag_is_an_error() {
        assert_eq!(
            usage_error(&["--json=yes", "f"]),
            "--json does not take a value"
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_arguments() {
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![b'f', 0xff]);
        let result = parse_args([bad.clone()]);
        let Ok(Command::Summarize(options)) = result else {
            panic!("unexpected result: {result:?}");
        };
        assert_eq!(options.files, [PathBuf::from(bad.clone())]);

        let err = parse_args([OsString::from("--target"), bad, OsString::from("f")]).unwrap_err();
        assert_eq!(err.to_string(), "--target: value is not valid UTF-8");
    }

    #[test]
    fn render_appends_newline_to_json() {
        let summary = Summary::new();
        assert!(render(&summary, true).ends_with("}\n"));
        assert_eq!(render(&summary, false), summary.to_text_report());
    }
}
