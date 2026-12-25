//! The `logsum` command-line interface.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```
//!
//! The binary is a thin wrapper around [`run`].

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::parse::Level;
use crate::summary::Summary;

/// One-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help and exit
  --                 treat all following arguments as files

Malformed lines are always counted, whatever the filters.";

/// Exit code for success.
pub const EXIT_OK: u8 = 0;
/// Exit code when a file cannot be read.
pub const EXIT_IO_ERROR: u8 = 1;
/// Exit code for bad usage.
pub const EXIT_USAGE: u8 = 2;

/// Parsed command-line options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub filter: Filter,
    pub json: bool,
    pub files: Vec<PathBuf>,
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Summarize(Options),
    Help,
}

/// A command-line usage error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    NoFiles,
    UnknownFlag(String),
    MissingValue(&'static str),
    InvalidLevel(String),
    /// A flag or flag value that is not valid UTF-8.
    InvalidUnicode(OsString),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no input files"),
            UsageError::UnknownFlag(flag) => write!(f, "unknown option '{flag}'"),
            UsageError::MissingValue(flag) => write!(f, "option '{flag}' requires a value"),
            UsageError::InvalidLevel(level) => write!(
                f,
                "invalid level '{level}' (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
            UsageError::InvalidUnicode(arg) => write!(f, "invalid UTF-8 in argument {arg:?}"),
        }
    }
}

impl std::error::Error for UsageError {}

/// Parses the arguments (excluding the program name).
///
/// Options may appear anywhere, also after files, and may be given as
/// `--opt VALUE` or `--opt=VALUE`. If an option is repeated, the last one wins.
/// Any other argument starting with `-` is an unknown option; use `--` before
/// file names that start with `-`.
pub fn parse_args<I, S>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut opts = Options::default();
    let mut args = args.into_iter().map(Into::into);
    let mut only_files = false;

    while let Some(arg) = args.next() {
        if only_files {
            opts.files.push(arg.into());
            continue;
        }
        // Non-UTF-8 arguments can only be file names.
        let Some(text) = arg.to_str() else {
            opts.files.push(arg.into());
            continue;
        };
        if text == "--" {
            only_files = true;
            continue;
        }
        if text == "-" || !text.starts_with('-') {
            opts.files.push(arg.into());
            continue;
        }

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (text, None),
        };
        let flag: &'static str = match name {
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--json" if inline_value.is_none() => {
                opts.json = true;
                continue;
            }
            "--min-level" => "--min-level",
            "--target" => "--target",
            _ => return Err(UsageError::UnknownFlag(text.to_owned())),
        };
        let value = match inline_value {
            Some(value) => value,
            None => {
                let value = args.next().ok_or(UsageError::MissingValue(flag))?;
                value.into_string().map_err(UsageError::InvalidUnicode)?
            }
        };
        match flag {
            "--min-level" => {
                let level = Level::from_name_ignore_case(&value)
                    .map_err(|_| UsageError::InvalidLevel(value))?;
                opts.filter.min_level = Some(level);
            }
            _ => opts.filter.target_prefix = Some(value),
        }
    }

    if opts.files.is_empty() {
        return Err(UsageError::NoFiles);
    }
    Ok(Command::Summarize(opts))
}

/// Summarizes one file, reading it line by line.
///
/// Invalid UTF-8 is replaced rather than rejected, so a few bad bytes don't
/// prevent summarizing the rest of the file.
pub fn summarize_file(path: &Path, filter: &Filter) -> io::Result<Summary> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut summary = Summary::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        summary.add_line_filtered(&String::from_utf8_lossy(&buf), filter);
    }
    Ok(summary)
}

/// Runs `logsum` with the given arguments (excluding the program name),
/// writing the summary to `stdout` and errors to `stderr`. Returns the
/// process exit code.
///
/// If any file cannot be read, every such file is reported and no summary is
/// printed, so a partial result is never mistaken for a complete one.
pub fn run<I, S>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let opts = match parse_args(args) {
        Ok(Command::Summarize(opts)) => opts,
        Ok(Command::Help) => {
            let _ = writeln!(stdout, "{USAGE}\n\n{HELP}");
            return EXIT_OK;
        }
        Err(err) => {
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let mut total = Summary::new();
    let mut failed = false;
    for path in &opts.files {
        match summarize_file(path, &opts.filter) {
            Ok(summary) => total.merge(&summary),
            Err(err) => {
                let _ = writeln!(stderr, "logsum: {}: {err}", path.display());
                failed = true;
            }
        }
    }
    if failed {
        return EXIT_IO_ERROR;
    }

    let output = if opts.json {
        total.render_json() + "\n"
    } else {
        total.render_text()
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_OK,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: error writing output: {err}");
            EXIT_IO_ERROR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().copied())
    }

    fn opts(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Summarize(opts)) => opts,
            other => panic!("expected options, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let o = opts(&["a.log", "b.log"]);
        assert_eq!(
            o.files,
            vec![PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert_eq!(o.filter, Filter::default());
        assert!(!o.json);
    }

    #[test]
    fn all_options() {
        let o = opts(&["--min-level", "WARN", "--target", "http", "--json", "a.log"]);
        assert_eq!(o.filter.min_level, Some(Level::Warn));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("http"));
        assert!(o.json);
        assert_eq!(o.files, vec![PathBuf::from("a.log")]);
    }

    #[test]
    fn level_is_case_insensitive() {
        assert_eq!(
            opts(&["--min-level", "warn", "f"]).filter.min_level,
            Some(Level::Warn)
        );
        assert_eq!(
            opts(&["--min-level", "Error", "f"]).filter.min_level,
            Some(Level::Error)
        );
    }

    #[test]
    fn equals_form_and_options_after_files() {
        let o = opts(&["a.log", "--min-level=debug", "--target=db", "b.log"]);
        assert_eq!(o.filter.min_level, Some(Level::Debug));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("db"));
        assert_eq!(o.files.len(), 2);
    }

    #[test]
    fn empty_target_prefix_is_allowed() {
        assert_eq!(
            opts(&["--target", "", "f"]).filter.target_prefix.as_deref(),
            Some("")
        );
    }

    #[test]
    fn last_repeated_option_wins() {
        let o = opts(&["--min-level", "error", "--min-level", "info", "f"]);
        assert_eq!(o.filter.min_level, Some(Level::Info));
    }

    #[test]
    fn double_dash_ends_options() {
        let o = opts(&["--", "--json", "-x"]);
        assert!(!o.json);
        assert_eq!(o.files, vec![PathBuf::from("--json"), PathBuf::from("-x")]);
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["-h", "file"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(parse(&[]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--json"]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--",]), Err(UsageError::NoFiles));
        assert_eq!(
            parse(&["--verbose", "f"]),
            Err(UsageError::UnknownFlag("--verbose".into()))
        );
        assert_eq!(
            parse(&["-v", "f"]),
            Err(UsageError::UnknownFlag("-v".into()))
        );
        assert_eq!(
            parse(&["--json=yes", "f"]),
            Err(UsageError::UnknownFlag("--json=yes".into()))
        );
        assert_eq!(
            parse(&["f", "--min-level"]),
            Err(UsageError::MissingValue("--min-level"))
        );
        assert_eq!(
            parse(&["f", "--target"]),
            Err(UsageError::MissingValue("--target"))
        );
        assert_eq!(
            parse(&["--min-level", "warning", "f"]),
            Err(UsageError::InvalidLevel("warning".into()))
        );
        assert_eq!(
            parse(&["--min-level=", "f"]),
            Err(UsageError::InvalidLevel("".into()))
        );
    }

    #[test]
    fn run_reports_usage_errors_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(["--min-level", "loud", "f"], &mut out, &mut err);
        assert_eq!(code, EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("invalid level 'loud'"), "{err}");
        assert!(err.contains(USAGE), "{err}");
    }
}
