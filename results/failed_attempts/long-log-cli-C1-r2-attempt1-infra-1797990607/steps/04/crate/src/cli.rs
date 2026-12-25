//! The `logsum` command-line interface: argument parsing, output formatting,
//! and the top-level [`run`] function used by the binary.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;

use crate::files::{FilesSummary, default_threads, summarize_files};
use crate::{Filter, Level, Summary};

/// One-line usage synopsis, printed on bad usage.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Full help text, printed for `--help`.
pub const HELP: &str = "\
usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

Summarize application log files.

options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.
";

/// Exit status for success.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit status when an input file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit status for bad command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// What the command line asks the program to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the help text.
    Help,
    /// Summarize files.
    Summarize(Options),
}

/// Options for summarizing files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of plain text.
    pub json: bool,
    /// Files to summarize, in order. Never empty after parsing.
    pub files: Vec<PathBuf>,
}

/// A problem with the command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// No input files were given.
    NoFiles,
    /// An argument looks like an option but is not one.
    UnknownOption(String),
    /// An option that takes a value was the last argument.
    MissingValue(&'static str),
    /// An option that takes no value was given one with `--option=value`.
    UnexpectedValue(&'static str),
    /// An option's value is not valid UTF-8.
    NotUnicode(&'static str),
    /// The `--min-level` value is not a level name.
    InvalidLevel(String),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no input files"),
            UsageError::UnknownOption(option) => write!(f, "unknown option '{option}'"),
            UsageError::MissingValue(option) => write!(f, "option '{option}' requires a value"),
            UsageError::UnexpectedValue(option) => {
                write!(f, "option '{option}' does not take a value")
            }
            UsageError::NotUnicode(option) => {
                write!(f, "value for option '{option}' is not valid UTF-8")
            }
            UsageError::InvalidLevel(level) => write!(
                f,
                "unknown level '{level}' (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
        }
    }
}

impl std::error::Error for UsageError {}

/// Parses command-line arguments, excluding the program name.
///
/// Options may appear anywhere among the files. An option's value may be given
/// as the next argument (`--target db`) or inline (`--target=db`). If an option
/// is repeated, the last occurrence wins. A lone `--` ends option parsing, so
/// that later arguments are taken as files even if they start with `-`.
///
/// # Errors
///
/// Returns a [`UsageError`] for an unknown option, an option missing its
/// value, an unknown level, or when no files are given.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let mut options = Options::default();
    let mut options_ended = false;

    while let Some(arg) = args.next() {
        // An argument that is not valid UTF-8 cannot be an option, so it can
        // only be a file name.
        let text = match arg.to_str() {
            Some(text) if !options_ended => text,
            _ => {
                options.files.push(arg.into());
                continue;
            }
        };
        if text == "--" {
            options_ended = true;
            continue;
        }
        if text == "-" || !text.starts_with('-') {
            options.files.push(arg.into());
            continue;
        }

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (text, None),
        };
        match name {
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::UnexpectedValue("--json"));
                }
                options.json = true;
            }
            "--min-level" => {
                let value = option_value("--min-level", inline_value, &mut args)?;
                let level =
                    parse_level_ignore_case(&value).ok_or(UsageError::InvalidLevel(value))?;
                options.filter.min_level = Some(level);
            }
            "--target" => {
                let value = option_value("--target", inline_value, &mut args)?;
                options.filter.target_prefix = Some(value);
            }
            _ => return Err(UsageError::UnknownOption(text.to_owned())),
        }
    }

    if options.files.is_empty() {
        return Err(UsageError::NoFiles);
    }
    Ok(Command::Summarize(options))
}

/// Returns the value of option `name`: `inline_value` if it was given as
/// `--name=value`, otherwise the next argument.
fn option_value(
    name: &'static str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    args.next()
        .ok_or(UsageError::MissingValue(name))?
        .into_string()
        .map_err(|_| UsageError::NotUnicode(name))
}

/// Parses a level name such as `WARN` or `warn`, ignoring ASCII case.
fn parse_level_ignore_case(name: &str) -> Option<Level> {
    Level::ALL
        .into_iter()
        .find(|level| level.as_str().eq_ignore_ascii_case(name))
}

/// Formats `summary` as plain text, one `key: count` line per field.
pub fn format_text(summary: &Summary) -> String {
    fields(summary)
        .map(|(key, count)| format!("{key}: {count}\n"))
        .collect()
}

/// Formats `summary` as a single line of JSON, followed by a newline.
pub fn format_json(summary: &Summary) -> String {
    let members: Vec<String> = fields(summary)
        .map(|(key, count)| format!("\"{key}\":{count}"))
        .collect();
    format!("{{{}}}\n", members.join(","))
}

/// Returns the output fields in order: total, malformed, then each level from
/// least to most severe. Keys are plain ASCII and need no JSON escaping.
fn fields(summary: &Summary) -> impl Iterator<Item = (String, u64)> + '_ {
    [
        ("total".to_owned(), summary.records()),
        ("malformed".to_owned(), summary.malformed()),
    ]
    .into_iter()
    .chain(
        summary
            .level_counts()
            .map(|(level, count)| (level.as_str().to_ascii_lowercase(), count)),
    )
}

/// Runs the program with `args` (excluding the program name), writing the
/// result to `stdout` and diagnostics to `stderr`. Returns the exit status.
///
/// Files are read in parallel. A file that cannot be read is reported on
/// `stderr` and skipped; the summary of the remaining files is still printed,
/// but the exit status is then [`EXIT_FAILURE`].
pub fn run<I, O, E>(args: I, stdout: &mut O, stderr: &mut E) -> u8
where
    I: IntoIterator<Item = OsString>,
    O: Write,
    E: Write,
{
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => return write_output(stdout, stderr, HELP),
        Err(err) => {
            // Errors writing diagnostics cannot be reported anywhere.
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let threads = default_threads(options.files.len());
    let FilesSummary { summary, errors } =
        summarize_files(&options.files, &options.filter, threads);
    for err in &errors {
        let _ = writeln!(stderr, "logsum: {err}");
    }

    let output = if options.json {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    match write_output(stdout, stderr, &output) {
        EXIT_SUCCESS if errors.is_empty() => EXIT_SUCCESS,
        _ => EXIT_FAILURE,
    }
}

/// Writes `output` to `stdout`, reporting any failure on `stderr`.
fn write_output<O: Write, E: Write>(stdout: &mut O, stderr: &mut E, output: &str) -> u8 {
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_SUCCESS,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().map(OsString::from))
    }

    fn summarize(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options, got {other:?}"),
        }
    }

    #[test]
    fn parses_files_only() {
        assert_eq!(
            summarize(&["a.log", "b.log"]),
            Options {
                files: vec!["a.log".into(), "b.log".into()],
                ..Options::default()
            }
        );
    }

    #[test]
    fn parses_all_options() {
        let options = summarize(&["--min-level", "WARN", "--target", "db", "--json", "a.log"]);
        assert_eq!(options.filter.min_level, Some(Level::Warn));
        assert_eq!(options.filter.target_prefix.as_deref(), Some("db"));
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("a.log")]);
    }

    #[test]
    fn options_may_follow_files() {
        let options = summarize(&["a.log", "--json", "b.log", "--min-level", "info"]);
        assert!(options.json);
        assert_eq!(options.filter.min_level, Some(Level::Info));
        assert_eq!(options.files.len(), 2);
    }

    #[test]
    fn accepts_inline_values() {
        let options = summarize(&["--min-level=error", "--target=http", "a.log"]);
        assert_eq!(options.filter.min_level, Some(Level::Error));
        assert_eq!(options.filter.target_prefix.as_deref(), Some("http"));
    }

    #[test]
    fn level_is_case_insensitive() {
        for name in ["warn", "WARN", "Warn", "wArN"] {
            assert_eq!(
                summarize(&["--min-level", name, "a.log"]).filter.min_level,
                Some(Level::Warn)
            );
        }
    }

    #[test]
    fn last_repeated_option_wins() {
        let options = summarize(&["--target", "a", "--target", "b", "x.log"]);
        assert_eq!(options.filter.target_prefix.as_deref(), Some("b"));
    }

    #[test]
    fn target_value_is_taken_verbatim() {
        let options = summarize(&["--target", "--json", "a.log"]);
        assert_eq!(options.filter.target_prefix.as_deref(), Some("--json"));
        assert!(!options.json);
    }

    #[test]
    fn double_dash_ends_options() {
        let options = summarize(&["--", "--json", "-"]);
        assert!(!options.json);
        assert_eq!(options.files, [PathBuf::from("--json"), PathBuf::from("-")]);
    }

    #[test]
    fn help_is_recognized() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["a.log", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_bad_usage() {
        assert_eq!(parse(&[]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--json"]), Err(UsageError::NoFiles));
        assert_eq!(
            parse(&["--verbose", "a.log"]),
            Err(UsageError::UnknownOption("--verbose".to_owned()))
        );
        assert_eq!(
            parse(&["-j", "a.log"]),
            Err(UsageError::UnknownOption("-j".to_owned()))
        );
        assert_eq!(
            parse(&["a.log", "--min-level"]),
            Err(UsageError::MissingValue("--min-level"))
        );
        assert_eq!(
            parse(&["a.log", "--target"]),
            Err(UsageError::MissingValue("--target"))
        );
        assert_eq!(
            parse(&["--min-level", "fatal", "a.log"]),
            Err(UsageError::InvalidLevel("fatal".to_owned()))
        );
        assert_eq!(
            parse(&["--min-level=", "a.log"]),
            Err(UsageError::InvalidLevel(String::new()))
        );
        assert_eq!(
            parse(&["--json=yes", "a.log"]),
            Err(UsageError::UnexpectedValue("--json"))
        );
    }

    #[test]
    fn formats_text_exactly() {
        let summary = Summary::from_text("t DEBUG a: m\nt INFO a: m\nt INFO b: m\nbad\n");
        assert_eq!(
            format_text(&summary),
            "total: 3\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 0\nerror: 0\n"
        );
    }

    #[test]
    fn formats_json_exactly() {
        let summary = Summary::from_text("t DEBUG a: m\nt INFO a: m\nt INFO b: m\nbad\n");
        assert_eq!(
            format_json(&summary),
            "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":0,\"error\":0}\n"
        );
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run(Vec::<OsString>::new(), &mut out, &mut err);
        assert_eq!(status, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("no input files"));
        assert!(err.contains(USAGE));
    }

    #[test]
    fn run_prints_help_on_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run([OsString::from("--help")], &mut out, &mut err);
        assert_eq!(status, EXIT_SUCCESS);
        assert_eq!(out, HELP.as_bytes());
        assert!(err.is_empty());
    }
}
