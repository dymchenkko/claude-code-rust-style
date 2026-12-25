//! The `logsum` command-line interface.
//!
//! The binary only collects the process arguments, calls [`parse_args`] and
//! [`run`], and maps the outcome to an exit code. Everything else lives here
//! so it can be tested without spawning a process.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

use crate::filter::Filter;
use crate::level::Level;
use crate::summary::Summary;

/// The one-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Exit code for success.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// Parsed command-line options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// Whether to print JSON instead of plain text.
    pub json: bool,
    /// The log files to summarize, in order. Never empty.
    pub files: Vec<PathBuf>,
}

/// What the user asked for on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Summarize files.
    Summarize(Options),
    /// Print help (`-h` or `--help`).
    Help,
}

/// Invalid command-line usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// No `FILE` arguments were given.
    NoFiles,
    /// An argument starting with `-` is not a known flag.
    UnknownFlag(String),
    /// A flag that takes a value was the last argument.
    MissingValue(&'static str),
    /// A flag that takes no value was given one with `--flag=value`.
    UnexpectedValue(&'static str),
    /// The `--min-level` value is not a level name.
    UnknownLevel(String),
    /// A flag or flag value is not valid UTF-8.
    NotUnicode(OsString),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no files given"),
            UsageError::UnknownFlag(flag) => {
                write!(f, "unknown flag {flag:?}")
            }
            UsageError::MissingValue(flag) => {
                write!(f, "{flag} requires a value")
            }
            UsageError::UnexpectedValue(flag) => {
                write!(f, "{flag} does not take a value")
            }
            UsageError::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?} (expected TRACE, DEBUG, INFO, WARN or \
                 ERROR)"
            ),
            UsageError::NotUnicode(arg) => {
                write!(f, "argument {arg:?} is not valid UTF-8")
            }
        }
    }
}

impl Error for UsageError {}

/// Parses the command-line arguments, excluding the program name.
///
/// Flags may appear anywhere, in either `--flag VALUE` or `--flag=VALUE`
/// form; if a flag is repeated, the last one wins. An argument of `--` ends
/// flag parsing, so later arguments are files even if they start with `-`.
///
/// # Errors
///
/// Returns a [`UsageError`] if the arguments are invalid.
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
        // A lone "-" is conventionally a file operand, not a flag.
        if !arg.as_encoded_bytes().starts_with(b"-") || arg == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }
        let arg = arg.into_string().map_err(UsageError::NotUnicode)?;
        let (name, inline_value) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        match name {
            "--" => {
                files.extend(args.by_ref().map(PathBuf::from));
            }
            "-h" | "--help" => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::UnexpectedValue("--json"));
                }
                json = true;
            }
            "--min-level" => {
                let value = flag_value("--min-level", inline_value, &mut args)?;
                filter.min_level = value
                    .to_ascii_uppercase()
                    .parse::<Level>()
                    .map_err(|_| UsageError::UnknownLevel(value))?;
            }
            "--target" => {
                filter.target_prefix = flag_value("--target", inline_value, &mut args)?;
            }
            _ => return Err(UsageError::UnknownFlag(arg)),
        }
    }

    if files.is_empty() {
        return Err(UsageError::NoFiles);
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
    inline_value: Option<String>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, UsageError> {
    match inline_value {
        Some(value) => Ok(value),
        None => args
            .next()
            .ok_or(UsageError::MissingValue(flag))?
            .into_string()
            .map_err(UsageError::NotUnicode),
    }
}

/// An error that stops [`run`].
#[derive(Debug)]
pub enum RunError {
    /// A log file could not be opened or read.
    Read {
        /// The file that failed.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
    /// The summary could not be written to the output.
    Write(io::Error),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Read { path, source } => {
                write!(f, "{}: {source}", path.display())
            }
            RunError::Write(source) => {
                write!(f, "cannot write output: {source}")
            }
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            RunError::Read { source, .. } | RunError::Write(source) => Some(source),
        }
    }
}

/// Summarizes the files in `options` and writes the report to `out`.
///
/// All files are read before anything is written, so if any file fails,
/// nothing is written.
///
/// # Errors
///
/// Returns a [`RunError`] if a file cannot be read or `out` cannot be
/// written.
pub fn run(options: &Options, out: &mut impl Write) -> Result<(), RunError> {
    let mut summary = Summary::new();
    for path in &options.files {
        let read_error = |source| RunError::Read {
            path: path.clone(),
            source,
        };
        let file = File::open(path).map_err(read_error)?;
        summary
            .add_reader(BufReader::new(file), &options.filter)
            .map_err(read_error)?;
    }
    let report = if options.json {
        summary.to_json() + "\n"
    } else {
        summary.to_text()
    };
    out.write_all(report.as_bytes())
        .and_then(|()| out.flush())
        .map_err(RunError::Write)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().copied())
    }

    fn options(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    #[test]
    fn files_only_uses_defaults() {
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
    fn parses_all_flags() {
        let options = options(&["--min-level", "WARN", "--target", "app::", "--json", "x"]);
        assert_eq!(options.filter.min_level, Level::Warn);
        assert_eq!(options.filter.target_prefix, "app::");
        assert!(options.json);
        assert_eq!(options.files, [PathBuf::from("x")]);
    }

    #[test]
    fn flags_may_follow_files() {
        let options = options(&["x", "--json", "y", "--min-level", "error"]);
        assert!(options.json);
        assert_eq!(options.filter.min_level, Level::Error);
        assert_eq!(options.files, [PathBuf::from("x"), PathBuf::from("y")]);
    }

    #[test]
    fn accepts_inline_values() {
        let options = options(&["--min-level=info", "--target=a=b", "x"]);
        assert_eq!(options.filter.min_level, Level::Info);
        assert_eq!(options.filter.target_prefix, "a=b");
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
            assert_eq!(
                options(&["--min-level", input, "x"]).filter.min_level,
                level
            );
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let options = options(&["--min-level", "error", "--min-level", "debug", "x"]);
        assert_eq!(options.filter.min_level, Level::Debug);
    }

    #[test]
    fn double_dash_ends_flags() {
        let options = options(&["--json", "--", "--min-level", "-"]);
        assert!(options.json);
        assert_eq!(
            options.files,
            [PathBuf::from("--min-level"), PathBuf::from("-")]
        );
    }

    #[test]
    fn help_flag() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["x", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_bad_usage() {
        let cases = [
            (&[][..], UsageError::NoFiles),
            (&["--json"][..], UsageError::NoFiles),
            (
                &["--verbose", "x"][..],
                UsageError::UnknownFlag("--verbose".into()),
            ),
            (&["-j", "x"][..], UsageError::UnknownFlag("-j".into())),
            (
                &["x", "--min-level"][..],
                UsageError::MissingValue("--min-level"),
            ),
            (&["x", "--target"][..], UsageError::MissingValue("--target")),
            (
                &["--json=yes", "x"][..],
                UsageError::UnexpectedValue("--json"),
            ),
            (
                &["--min-level", "warning", "x"][..],
                UsageError::UnknownLevel("warning".into()),
            ),
            (
                &["--min-level=", "x"][..],
                UsageError::UnknownLevel(String::new()),
            ),
        ];
        for (args, expected) in cases {
            assert_eq!(parse(args), Err(expected), "{args:?}");
        }
    }

    #[test]
    fn run_writes_report_for_selected_records() {
        let dir = std::env::temp_dir().join(format!("logsum-cli-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.log");
        std::fs::write(
            &path,
            "t INFO app: a\nt ERROR app: b\nt ERROR lib: c\nbad\n",
        )
        .unwrap();

        let mut options = options(&["--min-level", "warn", "--target", "app", "unused"]);
        options.files = vec![path.clone()];
        let mut out = Vec::new();
        run(&options, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\n\
             error: 1\n"
        );

        options.json = true;
        let mut out = Vec::new();
        run(&options, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":0,\
             \"warn\":0,\"error\":1}\n"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_reports_missing_file_and_writes_nothing() {
        let options = Options {
            filter: Filter::default(),
            json: false,
            files: vec!["/nonexistent/logsum/missing.log".into()],
        };
        let mut out = Vec::new();
        let err = run(&options, &mut out).unwrap_err();
        assert!(matches!(err, RunError::Read { .. }), "{err:?}");
        assert!(
            err.to_string()
                .starts_with("/nonexistent/logsum/missing.log: ")
        );
        assert!(out.is_empty());
    }
}
