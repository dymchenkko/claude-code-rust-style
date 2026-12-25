//! The `logsum` command-line interface.
//!
//! The binary is a thin wrapper around [`run`]; all argument handling,
//! file reading and output formatting lives here so it can be tested
//! without spawning a process.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;

use crate::{Filter, Level, Summary, default_threads, summarize_files};

/// Exit code for success.
pub const EXIT_OK: u8 = 0;
/// Exit code when some file cannot be read or output cannot be written.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
pub const EXIT_USAGE: u8 = 2;

/// The one-line usage synopsis.
pub const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...

Summarize application log files.

options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single JSON line
  -h, --help         print this help and exit

Malformed lines are always counted, whatever the filters.";

/// Output format for the summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// One `name: count` pair per line.
    #[default]
    Text,
    /// A single line of JSON.
    Json,
}

/// What the command line asks the tool to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the help text.
    Help,
    /// Summarize the given files.
    Summarize(Options),
}

/// Parsed options for summarizing files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Which records to count.
    pub filter: Filter,
    /// How to print the summary.
    pub format: Format,
    /// The files to read, in order. Never empty.
    pub files: Vec<PathBuf>,
}

/// An invalid command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    message: String,
}

impl UsageError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UsageError {}

/// Parses command-line arguments, not including the program name.
///
/// Options may appear before, after or between files, and accept their value
/// either as the next argument (`--min-level warn`) or after `=`
/// (`--min-level=warn`). If an option is repeated, the last value wins.
/// `--` ends option parsing; everything after it is a file.
///
/// # Errors
///
/// Returns a [`UsageError`] for an unknown option, an option missing its
/// value, an unknown level, a non-UTF-8 option, or no files.
pub fn parse_args<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let mut filter = Filter::new();
    let mut format = Format::Text;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str() else {
            // Non-UTF-8 arguments can only be file names.
            if arg.as_encoded_bytes().starts_with(b"-") {
                return Err(UsageError::new(format!(
                    "unknown option {}",
                    arg.to_string_lossy()
                )));
            }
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

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (text, None),
        };
        let mut value = || -> Result<String, UsageError> {
            if let Some(value) = inline_value.clone() {
                return Ok(value);
            }
            let next = args
                .next()
                .ok_or_else(|| UsageError::new(format!("option {name} requires a value")))?;
            next.into_string()
                .map_err(|_bad| UsageError::new(format!("value for {name} is not valid UTF-8")))
        };

        match name {
            "--min-level" => {
                let level: Level = value()?
                    .parse()
                    .map_err(|err| UsageError::new(format!("--min-level: {err}")))?;
                filter = filter.with_min_level(level);
            }
            "--target" => filter = filter.with_target_prefix(value()?),
            "--json" | "-h" | "--help" if inline_value.is_some() => {
                return Err(UsageError::new(format!("option {name} takes no value")));
            }
            "--json" => format = Format::Json,
            "-h" | "--help" => return Ok(Command::Help),
            _ => return Err(UsageError::new(format!("unknown option {name}"))),
        }
    }

    if files.is_empty() {
        return Err(UsageError::new("no input files"));
    }
    Ok(Command::Summarize(Options {
        filter,
        format,
        files,
    }))
}

/// Renders a summary in the given format, including the trailing newline.
///
/// # Examples
///
/// ```
/// use logsum::Summary;
/// use logsum::cli::{Format, render};
///
/// let summary = Summary::from_text("2026-11-21T10:00:00Z WARN app: hi\n");
/// assert_eq!(
///     render(&summary, Format::Json),
///     "{\"total\":1,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":1,\"error\":0}\n",
/// );
/// ```
#[must_use]
pub fn render(summary: &Summary, format: Format) -> String {
    use fmt::Write as _;

    let fields = [
        ("total", summary.records()),
        ("malformed", summary.malformed()),
    ]
    .into_iter()
    .chain(
        summary
            .levels()
            .map(|(level, count)| (level_key(level), count)),
    );

    let mut out = String::new();
    match format {
        Format::Text => {
            for (key, count) in fields {
                // Writing to a String cannot fail.
                let _ = writeln!(out, "{key}: {count}");
            }
        }
        Format::Json => {
            let body: Vec<String> = fields
                .map(|(key, count)| format!("\"{key}\":{count}"))
                .collect();
            out.push('{');
            out.push_str(&body.join(","));
            out.push_str("}\n");
        }
    }
    out
}

const fn level_key(level: Level) -> &'static str {
    match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}

/// Runs the tool with the given arguments (not including the program name)
/// and returns the process exit code.
///
/// The summary or help goes to `stdout`; usage and I/O errors go to
/// `stderr`. Files are processed in parallel. A file that cannot be read is
/// reported to `stderr` and skipped; the summary of the remaining files is
/// still printed, and the exit code is then [`EXIT_FAILURE`].
pub fn run<I, O, E>(args: I, stdout: &mut O, stderr: &mut E) -> u8
where
    I: IntoIterator,
    I::Item: Into<OsString>,
    O: Write,
    E: Write,
{
    // Failing to report to stderr leaves nothing else to do, so those write
    // errors are deliberately ignored.
    let options = match parse_args(args) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return match writeln!(stdout, "{HELP}") {
                Ok(()) => EXIT_OK,
                Err(_) => EXIT_FAILURE,
            };
        }
        Err(err) => {
            let _ = writeln!(stderr, "logsum: {err}\n{USAGE}");
            return EXIT_USAGE;
        }
    };

    let result = summarize_files(&options.files, &options.filter, default_threads());
    for err in &result.errors {
        let _ = writeln!(stderr, "logsum: {err}");
    }
    let code = if result.errors.is_empty() {
        EXIT_OK
    } else {
        EXIT_FAILURE
    };

    match stdout.write_all(render(&result.summary, options.format).as_bytes()) {
        Ok(()) => code,
        Err(err) => {
            let _ = writeln!(stderr, "logsum: cannot write output: {err}");
            EXIT_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        match parse_args(args.iter().copied()) {
            Ok(Command::Summarize(options)) => options,
            other => panic!("expected options for {args:?}, got {other:?}"),
        }
    }

    fn usage_error(args: &[&str]) -> String {
        match parse_args(args.iter().copied()) {
            Err(err) => err.to_string(),
            Ok(command) => panic!("expected usage error for {args:?}, got {command:?}"),
        }
    }

    #[test]
    fn files_only() {
        let opts = options(&["a.log", "b.log"]);
        assert_eq!(opts.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
        assert_eq!(opts.filter, Filter::new());
        assert_eq!(opts.format, Format::Text);
    }

    #[test]
    fn all_options() {
        let opts = options(&[
            "--min-level",
            "warn",
            "--target",
            "http.",
            "--json",
            "a.log",
        ]);
        assert_eq!(
            opts.filter,
            Filter::new()
                .with_min_level(Level::Warn)
                .with_target_prefix("http.")
        );
        assert_eq!(opts.format, Format::Json);
        assert_eq!(opts.files, [PathBuf::from("a.log")]);
    }

    #[test]
    fn options_after_files_and_equals_form() {
        let opts = options(&["a.log", "--min-level=ERROR", "--target=db", "b.log"]);
        assert_eq!(
            opts.filter,
            Filter::new()
                .with_min_level(Level::Error)
                .with_target_prefix("db")
        );
        assert_eq!(opts.files.len(), 2);
    }

    #[test]
    fn level_is_case_insensitive() {
        for value in ["WARN", "warn", "Warn"] {
            let opts = options(&["--min-level", value, "f"]);
            assert_eq!(opts.filter, Filter::new().with_min_level(Level::Warn));
        }
    }

    #[test]
    fn last_repeated_option_wins() {
        let opts = options(&["--min-level", "error", "--min-level", "debug", "f"]);
        assert_eq!(opts.filter, Filter::new().with_min_level(Level::Debug));
    }

    #[test]
    fn double_dash_ends_options() {
        let opts = options(&["--", "--json", "-x"]);
        assert_eq!(opts.format, Format::Text);
        assert_eq!(opts.files, [PathBuf::from("--json"), PathBuf::from("-x")]);
    }

    #[test]
    fn option_value_may_look_like_an_option() {
        let opts = options(&["--target", "--json", "f"]);
        assert_eq!(opts.filter, Filter::new().with_target_prefix("--json"));
        assert_eq!(opts.format, Format::Text);
    }

    #[test]
    fn help() {
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["-h", "--bogus"]), Ok(Command::Help));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(usage_error(&[]), "no input files");
        assert_eq!(usage_error(&["--json"]), "no input files");
        assert_eq!(usage_error(&["--verbose", "f"]), "unknown option --verbose");
        assert_eq!(usage_error(&["-j", "f"]), "unknown option -j");
        assert_eq!(
            usage_error(&["f", "--min-level"]),
            "option --min-level requires a value"
        );
        assert_eq!(
            usage_error(&["f", "--target"]),
            "option --target requires a value"
        );
        assert_eq!(
            usage_error(&["--min-level", "fatal", "f"]),
            "--min-level: unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        );
        assert_eq!(
            usage_error(&["--json=yes", "f"]),
            "option --json takes no value"
        );
    }

    #[test]
    fn renders_text_in_exact_form() {
        let summary = Summary::from_text(
            "t DEBUG a: m\nt INFO a: m\nt INFO a: m\nt INFO b: m\nt WARN a: m\n\
             t ERROR a: m\nt ERROR a: m\nbroken\n",
        );
        assert_eq!(
            render(&summary, Format::Text),
            "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
        );
        assert_eq!(
            render(&summary, Format::Json),
            "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
        );
    }

    #[test]
    fn run_reports_usage_errors_with_exit_code_2() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(["--nope"], &mut out, &mut err), EXIT_USAGE);
        assert!(out.is_empty());
        let err = String::from_utf8(err).expect("stderr is UTF-8");
        assert_eq!(err, format!("logsum: unknown option --nope\n{USAGE}\n"));
    }

    #[test]
    fn run_reports_missing_file_with_exit_code_1() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let missing = "/definitely/not/here.log";
        assert_eq!(run([missing], &mut out, &mut err), EXIT_FAILURE);
        let out = String::from_utf8(out).expect("stdout is UTF-8");
        assert_eq!(out, render(&Summary::new(), Format::Text));
        let err = String::from_utf8(err).expect("stderr is UTF-8");
        assert!(
            err.starts_with(&format!("logsum: cannot read {missing}: ")),
            "{err}"
        );
        assert_eq!(err.lines().count(), 1);
    }
}
