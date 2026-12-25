//! The `logsum` command line: argument parsing, running and output.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;

use crate::filter::Filter;
use crate::record::Level;
use crate::summary::Summary;

/// One-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

/// Exit code for a successful run.
pub const EXIT_OK: u8 = 0;
/// Exit code when a file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for bad usage.
pub const EXIT_USAGE: u8 = 2;

const HELP: &str = "\
Summarize application log files.

usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.
";

/// Parsed command-line options for a summarizing run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub filter: Filter,
    pub json: bool,
    pub files: Vec<PathBuf>,
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Summarize the files.
    Run(Options),
    /// Print the help text.
    Help,
}

/// A problem with the command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parses a level name case-insensitively (`warn`, `WARN`, `Warn`).
fn parse_level(value: &str) -> Result<Level, UsageError> {
    value.to_ascii_uppercase().parse().map_err(|_| {
        UsageError(format!(
            "unknown level {value:?} (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        ))
    })
}

/// Parses the arguments that follow the program name.
///
/// Flags may appear anywhere, and values may be given as `--flag VALUE` or
/// `--flag=VALUE`; if a flag is repeated, the last value wins. A lone `--`
/// ends option parsing, so later arguments are always file names. `-h` or
/// `--help` anywhere (before `--`) asks for help.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let mut options = Options::default();
    let mut help = false;

    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str() else {
            // Not valid UTF-8, so not one of our flags.
            if arg.as_encoded_bytes().starts_with(b"-") {
                return Err(UsageError(format!("unknown option {arg:?}")));
            }
            options.files.push(arg.into());
            continue;
        };
        if text == "--" {
            options.files.extend(args.by_ref().map(PathBuf::from));
            break;
        }
        if !text.starts_with('-') || text == "-" {
            options.files.push(arg.into());
            continue;
        }

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (text, None),
        };
        let mut value = |flag: &str| -> Result<String, UsageError> {
            match inline_value.clone() {
                Some(v) => Ok(v),
                None => match args.next() {
                    Some(v) => v
                        .into_string()
                        .map_err(|v| UsageError(format!("invalid value {v:?} for {flag}"))),
                    None => Err(UsageError(format!("{flag} requires a value"))),
                },
            }
        };
        match name {
            "--min-level" => options.filter.min_level = Some(parse_level(&value(name)?)?),
            "--target" => options.filter.target_prefix = Some(value(name)?),
            "--json" | "-h" | "--help" if inline_value.is_some() => {
                return Err(UsageError(format!("{name} does not take a value")));
            }
            "--json" => options.json = true,
            "-h" | "--help" => help = true,
            _ => return Err(UsageError(format!("unknown option {name:?}"))),
        }
    }

    if help {
        return Ok(Command::Help);
    }
    if options.files.is_empty() {
        return Err(UsageError("no input files".into()));
    }
    Ok(Command::Run(options))
}

/// Renders the summary in the plain-text format, one `name: count` per line.
pub fn render_text(summary: &Summary) -> String {
    let mut out = format!(
        "total: {}\nmalformed: {}\n",
        summary.records(),
        summary.malformed()
    );
    for (level, count) in summary.level_counts() {
        out.push_str(&format!(
            "{}: {count}\n",
            level.as_str().to_ascii_lowercase()
        ));
    }
    out
}

/// Renders the summary as a single JSON object (without a trailing newline).
pub fn render_json(summary: &Summary) -> String {
    let mut out = format!(
        "{{\"total\":{},\"malformed\":{}",
        summary.records(),
        summary.malformed()
    );
    for (level, count) in summary.level_counts() {
        out.push_str(&format!(
            ",\"{}\":{count}",
            level.as_str().to_ascii_lowercase()
        ));
    }
    out.push('}');
    out
}

/// Reads and summarizes every file in `options`, merging the results.
///
/// Invalid UTF-8 in a file is replaced rather than rejected, so a stray bad
/// byte only affects the line it is on. Fails on the first unreadable file.
pub fn summarize_files(options: &Options) -> Result<Summary, String> {
    let mut total = Summary::new();
    for path in &options.files {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut summary = Summary::new();
        summary.add_text_filtered(&String::from_utf8_lossy(&bytes), &options.filter);
        total.merge(&summary);
    }
    Ok(total)
}

/// Runs the tool with the given arguments (excluding the program name) and
/// returns the process exit code.
pub fn run<I>(args: I, stdout: &mut impl Write, stderr: &mut impl Write) -> u8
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
            let _ = writeln!(stderr, "logsum: {e}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let summary = match summarize_files(&options) {
        Ok(summary) => summary,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: {e}");
            return EXIT_FAILURE;
        }
    };

    let output = if options.json {
        render_json(&summary) + "\n"
    } else {
        render_text(&summary)
    };
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => EXIT_OK,
        Err(e) => {
            let _ = writeln!(stderr, "logsum: writing output: {e}");
            EXIT_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_opts(args: &[&str]) -> Options {
        match parse_args(args.iter().copied()) {
            Ok(Command::Run(o)) => o,
            other => panic!("{args:?}: expected Run, got {other:?}"),
        }
    }

    fn usage_err(args: &[&str]) -> String {
        match parse_args(args.iter().copied()) {
            Err(UsageError(msg)) => msg,
            other => panic!("{args:?}: expected usage error, got {other:?}"),
        }
    }

    #[test]
    fn files_only() {
        let o = run_opts(&["a.log", "b.log"]);
        assert_eq!(
            o.files,
            vec![PathBuf::from("a.log"), PathBuf::from("b.log")]
        );
        assert_eq!(o.filter, Filter::default());
        assert!(!o.json);
    }

    #[test]
    fn all_flags_in_any_position() {
        let o = run_opts(&[
            "a.log",
            "--min-level",
            "warn",
            "--json",
            "b.log",
            "--target",
            "db",
        ]);
        assert_eq!(o.files.len(), 2);
        assert_eq!(o.filter.min_level, Some(Level::Warn));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("db"));
        assert!(o.json);
    }

    #[test]
    fn equals_form() {
        let o = run_opts(&["--min-level=Error", "--target=http.", "f"]);
        assert_eq!(o.filter.min_level, Some(Level::Error));
        assert_eq!(o.filter.target_prefix.as_deref(), Some("http."));
    }

    #[test]
    fn level_is_case_insensitive() {
        for (input, level) in [
            ("TRACE", Level::Trace),
            ("debug", Level::Debug),
            ("Info", Level::Info),
            ("wArN", Level::Warn),
            ("error", Level::Error),
        ] {
            assert_eq!(
                run_opts(&["--min-level", input, "f"]).filter.min_level,
                Some(level)
            );
        }
    }

    #[test]
    fn last_repeated_flag_wins() {
        let o = run_opts(&["--min-level", "error", "--min-level", "debug", "f"]);
        assert_eq!(o.filter.min_level, Some(Level::Debug));
    }

    #[test]
    fn double_dash_ends_options() {
        let o = run_opts(&["--json", "--", "--json", "-x"]);
        assert!(o.json);
        assert_eq!(o.files, vec![PathBuf::from("--json"), PathBuf::from("-x")]);
    }

    #[test]
    fn lone_dash_is_a_file() {
        assert_eq!(run_opts(&["-"]).files, vec![PathBuf::from("-")]);
    }

    #[test]
    fn help() {
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["f", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(usage_err(&[]), "no input files");
        assert_eq!(usage_err(&["--json"]), "no input files");
        assert_eq!(
            usage_err(&["--verbose", "f"]),
            "unknown option \"--verbose\""
        );
        assert_eq!(usage_err(&["-v", "f"]), "unknown option \"-v\"");
        assert_eq!(
            usage_err(&["f", "--min-level"]),
            "--min-level requires a value"
        );
        assert_eq!(usage_err(&["f", "--target"]), "--target requires a value");
        assert_eq!(
            usage_err(&["--min-level", "fatal", "f"]),
            "unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            usage_err(&["--json=yes", "f"]),
            "--json does not take a value"
        );
    }

    const SAMPLE: &str = "\
ts INFO http.server: a
ts WARN http.server: b
ts ERROR db: c
garbage
ts DEBUG cache: d
";

    #[test]
    fn text_output_format() {
        assert_eq!(
            render_text(&Summary::from_text(SAMPLE)),
            "total: 4\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 1\nwarn: 1\nerror: 1\n"
        );
    }

    #[test]
    fn json_output_format() {
        assert_eq!(
            render_json(&Summary::from_text(SAMPLE)),
            r#"{"total":4,"malformed":1,"trace":0,"debug":1,"info":1,"warn":1,"error":1}"#
        );
    }

    #[test]
    fn usage_error_exit_code_and_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--bogus", "f"], &mut out, &mut err), EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("unknown option"), "{err}");
        assert!(err.contains(USAGE), "{err}");
    }

    #[test]
    fn help_goes_to_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--help"], &mut out, &mut err), EXIT_OK);
        assert!(String::from_utf8(out).unwrap().contains(USAGE));
        assert!(err.is_empty());
    }
}
