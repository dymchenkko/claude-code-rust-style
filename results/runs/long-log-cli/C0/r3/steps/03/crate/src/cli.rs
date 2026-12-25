//! Command-line interface: argument parsing, running, and output formatting.
//!
//! The `logsum` binary is a thin wrapper around [`main`].

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::parse::Level;
use crate::summary::{Filter, Summary};

/// Short usage message, printed on bad usage and for `--help`.
pub const USAGE: &str = "\
usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON object
  -h, --help         print this help";

/// Exit code for bad usage.
pub const EXIT_USAGE: u8 = 2;
/// Exit code when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;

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
    Run(Options),
    Help,
}

/// Bad usage of the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    NoFiles,
    UnknownFlag(String),
    MissingValue(&'static str),
    UnexpectedValue(&'static str),
    UnknownLevel(String),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoFiles => f.write_str("no input files"),
            UsageError::UnknownFlag(flag) => write!(f, "unknown option {flag:?}"),
            UsageError::MissingValue(flag) => write!(f, "option {flag} requires a value"),
            UsageError::UnexpectedValue(flag) => write!(f, "option {flag} does not take a value"),
            UsageError::UnknownLevel(level) => write!(
                f,
                "unknown level {level:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
            ),
        }
    }
}

impl std::error::Error for UsageError {}

/// Parses a level name case-insensitively (`warn`, `Warn`, `WARN`).
pub fn parse_level_arg(s: &str) -> Result<Level, UsageError> {
    s.to_ascii_uppercase()
        .parse()
        .map_err(|_| UsageError::UnknownLevel(s.to_owned()))
}

/// Parses the arguments (excluding the program name).
///
/// Options may appear anywhere, in the forms `--flag VALUE` or `--flag=VALUE`;
/// if repeated, the last one wins. `--` ends option parsing, and a lone `-` is
/// treated as a file name.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut opts = Options::default();
    let mut args = args.into_iter().map(Into::into);
    let mut only_files = false;

    while let Some(arg) = args.next() {
        let is_option = !only_files && arg.as_encoded_bytes().starts_with(b"-") && arg != "-";
        if !is_option {
            opts.files.push(arg.into());
            continue;
        }
        // Options are ASCII, so a non-UTF-8 option can't be a known one.
        let Some(arg_str) = arg.to_str() else {
            return Err(UsageError::UnknownFlag(arg.to_string_lossy().into_owned()));
        };
        let (name, inline_value) = match arg_str.split_once('=') {
            Some((n, v)) => (n, Some(v.to_owned())),
            None => (arg_str, None),
        };

        let mut value = |flag: &'static str| -> Result<String, UsageError> {
            match inline_value.clone() {
                Some(v) => Ok(v),
                None => args
                    .next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .ok_or(UsageError::MissingValue(flag)),
            }
        };

        match name {
            "--" if inline_value.is_none() => only_files = true,
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err(UsageError::UnexpectedValue("--json"));
                }
                opts.json = true;
            }
            "--min-level" => {
                opts.filter.min_level = Some(parse_level_arg(&value("--min-level")?)?);
            }
            "--target" => opts.filter.target_prefix = Some(value("--target")?),
            _ => return Err(UsageError::UnknownFlag(arg_str.to_owned())),
        }
    }

    if opts.files.is_empty() {
        return Err(UsageError::NoFiles);
    }
    Ok(Command::Run(opts))
}

/// Formats a summary in the plain-text output form.
pub fn format_text(summary: &Summary) -> String {
    let mut out = format!(
        "total: {}\nmalformed: {}\n",
        summary.records(),
        summary.malformed()
    );
    for (level, count) in summary.levels() {
        out.push_str(&format!(
            "{}: {count}\n",
            level.as_str().to_ascii_lowercase()
        ));
    }
    out
}

/// Formats a summary as a single-line JSON object (with trailing newline).
pub fn format_json(summary: &Summary) -> String {
    let mut out = format!(
        "{{\"total\":{},\"malformed\":{}",
        summary.records(),
        summary.malformed()
    );
    for (level, count) in summary.levels() {
        out.push_str(&format!(
            ",\"{}\":{count}",
            level.as_str().to_ascii_lowercase()
        ));
    }
    out.push_str("}\n");
    out
}

/// Error while running: a file couldn't be read.
#[derive(Debug)]
pub struct FileError {
    pub path: PathBuf,
    pub source: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Summarizes all files in `opts`, merging the per-file summaries.
pub fn summarize_files(opts: &Options) -> Result<Summary, FileError> {
    let mut total = Summary::new();
    for path in &opts.files {
        let wrap = |source| FileError {
            path: path.clone(),
            source,
        };
        let file = File::open(path).map_err(wrap)?;
        let mut summary = Summary::new();
        summary
            .add_reader(BufReader::new(file), &opts.filter)
            .map_err(wrap)?;
        total.merge(&summary);
    }
    Ok(total)
}

/// Entry point for the binary: parses `args` (excluding the program name),
/// runs, and returns the process exit code.
pub fn main<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> ExitCode
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let opts = match parse_args(args) {
        Ok(Command::Run(opts)) => opts,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{USAGE}") {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(EXIT_FAILURE),
            };
        }
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    let summary = match summarize_files(&opts) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}");
            return ExitCode::from(EXIT_FAILURE);
        }
    };

    let output = if opts.json {
        format_json(&summary)
    } else {
        format_text(&summary)
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: error writing output: {e}");
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        parse_args(args.iter().copied())
    }

    fn run_opts(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Run(opts)) => opts,
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let opts = run_opts(&["a.log", "b.log"]);
        assert_eq!(
            opts.files,
            vec![PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert_eq!(opts.filter, Filter::default());
        assert!(!opts.json);
    }

    #[test]
    fn all_options_in_any_position() {
        let opts = run_opts(&[
            "a.log",
            "--min-level",
            "warn",
            "--json",
            "b.log",
            "--target",
            "http",
        ]);
        assert_eq!(opts.filter.min_level, Some(Level::Warn));
        assert_eq!(opts.filter.target_prefix.as_deref(), Some("http"));
        assert!(opts.json);
        assert_eq!(opts.files.len(), 2);
    }

    #[test]
    fn equals_form() {
        let opts = run_opts(&["--min-level=ERROR", "--target=db.", "f"]);
        assert_eq!(opts.filter.min_level, Some(Level::Error));
        assert_eq!(opts.filter.target_prefix.as_deref(), Some("db."));
    }

    #[test]
    fn level_is_case_insensitive() {
        for s in ["warn", "WARN", "Warn", "wArN"] {
            assert_eq!(parse_level_arg(s), Ok(Level::Warn));
        }
        for level in Level::ALL {
            assert_eq!(parse_level_arg(level.as_str()), Ok(level));
        }
    }

    #[test]
    fn last_option_wins() {
        let opts = run_opts(&["--min-level", "info", "--min-level", "error", "f"]);
        assert_eq!(opts.filter.min_level, Some(Level::Error));
    }

    #[test]
    fn double_dash_ends_options() {
        let opts = run_opts(&["--", "--json", "-"]);
        assert!(!opts.json);
        assert_eq!(
            opts.files,
            vec![PathBuf::from("--json"), PathBuf::from("-")]
        );
    }

    #[test]
    fn help() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["f", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(parse(&[]), Err(UsageError::NoFiles));
        assert_eq!(parse(&["--json"]), Err(UsageError::NoFiles));
        assert_eq!(
            parse(&["--verbose", "f"]),
            Err(UsageError::UnknownFlag("--verbose".into()))
        );
        assert_eq!(
            parse(&["-j", "f"]),
            Err(UsageError::UnknownFlag("-j".into()))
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
            parse(&["--min-level", "fatal", "f"]),
            Err(UsageError::UnknownLevel("fatal".into()))
        );
        assert_eq!(
            parse(&["--min-level=", "f"]),
            Err(UsageError::UnknownLevel("".into()))
        );
        assert_eq!(
            parse(&["--json=yes", "f"]),
            Err(UsageError::UnexpectedValue("--json"))
        );
    }

    const LOG: &str = "\
t DEBUG app: a
t INFO app: b
t INFO http: c
t INFO http: d
t WARN http: e
t ERROR db: f
t ERROR db: g
not a record
";

    #[test]
    fn text_format_is_exact() {
        assert_eq!(
            format_text(&Summary::from_text(LOG)),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
        );
    }

    #[test]
    fn json_format_is_exact() {
        assert_eq!(
            format_json(&Summary::from_text(LOG)),
            "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
        );
    }

    #[test]
    fn main_reports_usage_errors_with_exit_code_2() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main(["--bogus"], &mut out, &mut err);
        assert_eq!(code, ExitCode::from(EXIT_USAGE));
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("unknown option \"--bogus\""), "{err}");
        assert!(err.contains("usage: logsum"), "{err}");
    }

    #[test]
    fn main_reports_missing_file_with_exit_code_1() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main(["/definitely/not/here.log"], &mut out, &mut err);
        assert_eq!(code, ExitCode::from(EXIT_FAILURE));
        assert!(out.is_empty());
        assert!(
            String::from_utf8(err)
                .unwrap()
                .contains("/definitely/not/here.log")
        );
    }
}
