//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`], so that argument parsing,
//! file handling and output formatting can be tested without spawning a
//! process.

use std::ffi::OsString;
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::record::Level;
use crate::summary::{Filter, Summary};

/// Exit code for success.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for bad command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// One-line usage summary, printed on usage errors.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN or ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.";

/// What the command line asks `logsum` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print help and exit successfully.
    Help,
    /// Summarize files.
    Summarize(Args),
}

/// Arguments for summarizing files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of plain text.
    pub json: bool,
    /// The files to summarize, in order. Never empty.
    pub files: Vec<PathBuf>,
}

/// A problem with the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UsageError {
    /// No files were given.
    NoFiles,
    /// An argument starting with `-` is not a known flag.
    UnknownFlag(String),
    /// A flag that takes a value was the last argument.
    MissingValue(&'static str),
    /// A flag that takes no value was given one with `=`.
    UnexpectedValue(&'static str),
    /// A flag's value is not valid UTF-8.
    NonUnicodeValue(&'static str),
    /// A flag that takes a value was given more than once.
    DuplicateFlag(&'static str),
    /// The `--min-level` value is not a level name.
    UnknownLevel(String),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no files given"),
            UsageError::UnknownFlag(flag) => write!(f, "unknown flag `{flag}`"),
            UsageError::MissingValue(flag) => write!(f, "`{flag}` requires a value"),
            UsageError::UnexpectedValue(flag) => write!(f, "`{flag}` does not take a value"),
            UsageError::NonUnicodeValue(flag) => {
                write!(f, "the value of `{flag}` is not valid UTF-8")
            }
            UsageError::DuplicateFlag(flag) => write!(f, "`{flag}` given more than once"),
            UsageError::UnknownLevel(level) => write!(
                f,
                "unknown level `{level}` (expected TRACE, DEBUG, INFO, WARN or ERROR)",
            ),
        }
    }
}

impl std::error::Error for UsageError {}

/// Parses command-line arguments, not including the program name.
///
/// Flag values may be given as a separate argument (`--target db`) or
/// attached with `=` (`--target=db`). An argument `--` ends flag parsing, so
/// that later arguments are treated as files even if they start with `-`. A
/// lone `-` is treated as a file name.
///
/// # Errors
///
/// Returns a [`UsageError`] if the arguments are invalid.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let mut min_level = None;
    let mut target_prefix = None;
    let mut json = false;
    let mut files = Vec::new();
    let mut flags_done = false;

    while let Some(arg) = args.next() {
        if flags_done || !is_flag(&arg) {
            files.push(PathBuf::from(arg));
            continue;
        }
        let Some(arg) = arg.to_str() else {
            return Err(UsageError::UnknownFlag(arg.to_string_lossy().into_owned()));
        };
        let (name, inline_value) = match arg.split_once('=') {
            // `--=x` is not split, so it is reported as an unknown flag.
            Some((name, value)) if name.len() > 2 && name.starts_with("--") => (name, Some(value)),
            _ => (arg, None),
        };
        match name {
            "--" => flags_done = true,
            "-h" | "--help" => {
                reject_value("--help", inline_value)?;
                return Ok(Command::Help);
            }
            "--json" => {
                reject_value("--json", inline_value)?;
                json = true;
            }
            "--min-level" => {
                const FLAG: &str = "--min-level";
                let value = flag_value(FLAG, inline_value, &mut args)?;
                let level = value
                    .parse::<Level>()
                    .map_err(|_| UsageError::UnknownLevel(value.clone()))?;
                set_once(&mut min_level, level, FLAG)?;
            }
            "--target" => {
                const FLAG: &str = "--target";
                let value = flag_value(FLAG, inline_value, &mut args)?;
                set_once(&mut target_prefix, value, FLAG)?;
            }
            _ => return Err(UsageError::UnknownFlag(arg.to_owned())),
        }
    }

    if files.is_empty() {
        return Err(UsageError::NoFiles);
    }
    Ok(Command::Summarize(Args {
        filter: Filter {
            min_level,
            target_prefix,
        },
        json,
        files,
    }))
}

/// Returns whether `arg` looks like a flag: it starts with `-` and is not
/// just `-`.
fn is_flag(arg: &OsString) -> bool {
    let bytes = arg.as_encoded_bytes();
    bytes.len() > 1 && bytes[0] == b'-'
}

/// Returns the value of `flag`: the inline `=` value if present, otherwise
/// the next argument.
fn flag_value(
    flag: &'static str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    args.next()
        .ok_or(UsageError::MissingValue(flag))?
        .into_string()
        .map_err(|_| UsageError::NonUnicodeValue(flag))
}

/// Fails if a flag that takes no value was given one with `=`.
fn reject_value(flag: &'static str, inline_value: Option<&str>) -> Result<(), UsageError> {
    match inline_value {
        Some(_) => Err(UsageError::UnexpectedValue(flag)),
        None => Ok(()),
    }
}

/// Stores `value` in `slot`, failing if `flag` was already given.
fn set_once<T>(slot: &mut Option<T>, value: T, flag: &'static str) -> Result<(), UsageError> {
    if slot.is_some() {
        return Err(UsageError::DuplicateFlag(flag));
    }
    *slot = Some(value);
    Ok(())
}

/// Runs `logsum` with the given arguments (not including the program name)
/// and returns the process exit code.
///
/// The summary is written to `stdout`; usage and file errors go to `stderr`.
/// If any file cannot be read, nothing is written to `stdout`, so a partial
/// summary is never mistaken for a complete one.
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    // Failures to write to stderr are ignored: there is nowhere left to report
    // them, and the exit code already signals the failure.
    let args = match parse_args(args) {
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}\n\n{HELP}") {
                Ok(()) => EXIT_SUCCESS,
                Err(_) => EXIT_FAILURE,
            };
        }
        Ok(Command::Summarize(args)) => args,
        Err(error) => {
            let _ = writeln!(stderr, "logsum: {error}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let mut summary = Summary::new();
    for path in &args.files {
        let result = File::open(path)
            .and_then(|file| summary.add_reader(BufReader::new(file), &args.filter));
        if let Err(error) = result {
            let _ = writeln!(stderr, "logsum: {}: {error}", path.display());
            return EXIT_FAILURE;
        }
    }

    let output = if args.json {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => EXIT_SUCCESS,
        Err(error) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {error}");
            EXIT_FAILURE
        }
    }
}

/// Formats `summary` as one `name: count` line per field.
fn format_text(summary: &Summary) -> String {
    let mut out = String::new();
    for (name, count) in fields(summary) {
        // Writing to a `String` cannot fail.
        let _ = writeln!(out, "{name}: {count}");
    }
    out
}

/// Formats `summary` as a single-line JSON object followed by a newline.
fn format_json(summary: &Summary) -> String {
    let mut out = String::from("{");
    for (i, (name, count)) in fields(summary).enumerate() {
        if i > 0 {
            out.push(',');
        }
        // Names are fixed ASCII identifiers, so they need no escaping.
        let _ = write!(out, "\"{name}\":{count}");
    }
    out.push_str("}\n");
    out
}

/// Returns the reported fields in output order.
fn fields(summary: &Summary) -> impl Iterator<Item = (&'static str, u64)> + '_ {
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

/// Returns the lowercase output key for `level`.
fn level_key(level: Level) -> &'static str {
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

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().map(OsString::from))
    }

    fn summarize(args: &[&str]) -> Args {
        match parse(args) {
            Ok(Command::Summarize(args)) => args,
            other => panic!("expected Summarize, got {other:?}"),
        }
    }

    #[test]
    fn parses_files_only() {
        let args = summarize(&["a.log", "b.log"]);
        assert_eq!(args.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
        assert_eq!(args.filter, Filter::default());
        assert!(!args.json);
    }

    #[test]
    fn parses_all_flags_in_any_position() {
        let args = summarize(&[
            "a.log",
            "--min-level",
            "warn",
            "--json",
            "--target",
            "db",
            "b.log",
        ]);
        assert_eq!(args.filter.min_level, Some(Level::Warn));
        assert_eq!(args.filter.target_prefix.as_deref(), Some("db"));
        assert!(args.json);
        assert_eq!(args.files.len(), 2);
    }

    #[test]
    fn parses_inline_values() {
        let args = summarize(&["--min-level=ERROR", "--target=http.", "a.log"]);
        assert_eq!(args.filter.min_level, Some(Level::Error));
        assert_eq!(args.filter.target_prefix.as_deref(), Some("http."));
    }

    #[test]
    fn level_is_case_insensitive() {
        for value in ["WARN", "warn", "Warn"] {
            let args = summarize(&["--min-level", value, "a.log"]);
            assert_eq!(args.filter.min_level, Some(Level::Warn));
        }
    }

    #[test]
    fn double_dash_ends_flags() {
        let args = summarize(&["--", "--json", "-"]);
        assert!(!args.json);
        assert_eq!(args.files, [PathBuf::from("--json"), PathBuf::from("-")]);
    }

    #[test]
    fn help_flag() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_no_files() {
        assert_eq!(parse(&[]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--json"]), Err(UsageError::NoFiles));
    }

    #[test]
    fn rejects_unknown_flags() {
        for flag in ["--verbose", "-x", "--min_level", "---", "--=x"] {
            assert_eq!(
                parse(&[flag, "a.log"]),
                Err(UsageError::UnknownFlag(flag.to_owned())),
            );
        }
    }

    #[test]
    fn rejects_missing_value() {
        assert_eq!(
            parse(&["a.log", "--min-level"]),
            Err(UsageError::MissingValue("--min-level")),
        );
        assert_eq!(
            parse(&["a.log", "--target"]),
            Err(UsageError::MissingValue("--target")),
        );
    }

    #[test]
    fn rejects_unknown_level() {
        assert_eq!(
            parse(&["--min-level", "fatal", "a.log"]),
            Err(UsageError::UnknownLevel("fatal".to_owned())),
        );
        assert_eq!(
            parse(&["--min-level=", "a.log"]),
            Err(UsageError::UnknownLevel(String::new())),
        );
    }

    #[test]
    fn rejects_duplicate_value_flags() {
        assert_eq!(
            parse(&["--target", "a", "--target", "b", "x.log"]),
            Err(UsageError::DuplicateFlag("--target")),
        );
        assert_eq!(
            parse(&["--min-level", "info", "--min-level=warn", "x.log"]),
            Err(UsageError::DuplicateFlag("--min-level")),
        );
    }

    #[test]
    fn rejects_value_for_switch() {
        assert_eq!(
            parse(&["--json=yes", "a.log"]),
            Err(UsageError::UnexpectedValue("--json")),
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_file_names_are_allowed() {
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(b"caf\xe9.log".to_vec());
        let parsed = parse_args([name.clone()]);
        let Ok(Command::Summarize(args)) = parsed else {
            panic!("expected Summarize, got {parsed:?}");
        };
        assert_eq!(args.files, [PathBuf::from(name)]);
    }

    fn example_summary() -> Summary {
        Summary::from_text(
            "\
ts DEBUG a: m
ts INFO a: m
ts INFO a: m
ts INFO a: m
ts WARN a: m
ts ERROR a: m
ts ERROR a: m
bad
",
        )
    }

    #[test]
    fn formats_text() {
        assert_eq!(
            format_text(&example_summary()),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
        );
    }

    #[test]
    fn formats_json() {
        assert_eq!(
            format_json(&example_summary()),
            "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
        );
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run([OsString::from("--bogus")], &mut out, &mut err);
        assert_eq!(code, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert_eq!(err, format!("logsum: unknown flag `--bogus`\n{USAGE}\n"));
    }
}
