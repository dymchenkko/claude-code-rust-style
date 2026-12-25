//! Command-line entry point: summarizes log files and prints level counts.
//!
//! ```text
//! logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...
//! ```
//!
//! Exit codes: `0` on success, `1` if a file could not be read, `2` for bad
//! usage.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use logsum::{Filter, Level, Summary};
use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const HELP: &str = "\
Summarize application log files.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN, ERROR; any case)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print a single JSON object instead of text
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.";

/// Exit code for bad command-line usage, following the common Unix convention.
const USAGE_EXIT_CODE: u8 = 2;

/// What the user asked the program to do.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Run(Options),
    Help,
}

/// Validated options for a summary run.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
}

/// Parses the command-line arguments, excluding the program name.
///
/// Accepts `--opt VALUE` and `--opt=VALUE`; `--` ends option parsing. If an
/// option is repeated, the last occurrence wins. On error, returns a short
/// message describing the problem.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut min_level = Level::Trace;
    let mut prefix = String::new();
    let mut json = false;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        // Non-UTF-8 arguments can only be file names.
        let Some(text) = arg.to_str() else {
            files.push(arg.into());
            continue;
        };
        let (flag, inline_value) = match text.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (text, None),
        };
        match flag {
            "--" => {
                files.extend(args.by_ref().map(PathBuf::from));
            }
            "-h" | "--help" => return Ok(Command::Help),
            "--json" if inline_value.is_none() => json = true,
            "--json" => return Err("option `--json` does not take a value".to_owned()),
            "--min-level" => {
                let value = option_value(flag, inline_value, &mut args)?;
                min_level = value.parse().map_err(|err| format!("{err}"))?;
            }
            "--target" => prefix = option_value(flag, inline_value, &mut args)?,
            _ if flag.starts_with('-') && flag != "-" => {
                return Err(format!("unknown option `{flag}`"));
            }
            _ => files.push(PathBuf::from(text)),
        }
    }

    if files.is_empty() {
        return Err("no input files".to_owned());
    }
    Ok(Command::Run(Options {
        filter: Filter::new().min_level(min_level).target_prefix(prefix),
        json,
        files,
    }))
}

/// Returns the value for `flag`, either given inline or as the next argument.
fn option_value(
    flag: &str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, String> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    args.next()
        .ok_or_else(|| format!("option `{flag}` requires a value"))?
        .into_string()
        .map_err(|_not_utf8| format!("value for `{flag}` is not valid UTF-8"))
}

/// Writes the summary as `key: value` lines.
fn write_text(out: &mut impl Write, summary: &Summary) -> io::Result<()> {
    writeln!(out, "total: {}", summary.records())?;
    writeln!(out, "malformed: {}", summary.malformed())?;
    for (level, count) in summary.levels() {
        writeln!(out, "{}: {count}", level.as_str().to_ascii_lowercase())?;
    }
    Ok(())
}

/// Writes the summary as a single-line JSON object with the same keys.
fn write_json(out: &mut impl Write, summary: &Summary) -> io::Result<()> {
    // Keys are fixed ASCII identifiers and values are integers, so no
    // escaping is needed.
    write!(
        out,
        "{{\"total\":{},\"malformed\":{}",
        summary.records(),
        summary.malformed()
    )?;
    for (level, count) in summary.levels() {
        write!(out, ",\"{}\":{count}", level.as_str().to_ascii_lowercase())?;
    }
    writeln!(out, "}}")
}

fn main() -> ExitCode {
    let options = match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Run(options)) => options,
        Ok(Command::Help) => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("logsum: {message}\n{USAGE}");
            return ExitCode::from(USAGE_EXIT_CODE);
        }
    };

    // Read every file so all errors are reported, but don't print a partial
    // summary if any of them failed.
    let mut summary = Summary::with_filter(options.filter);
    let mut failed = false;
    for path in &options.files {
        let result = File::open(path).and_then(|file| summary.add_reader(BufReader::new(file)));
        if let Err(err) = result {
            eprintln!("logsum: {}: {err}", path.display());
            failed = true;
        }
    }
    if failed {
        return ExitCode::FAILURE;
    }

    let mut stdout = io::stdout().lock();
    let written = if options.json {
        write_json(&mut stdout, &summary)
    } else {
        write_text(&mut stdout, &summary)
    };
    match written.and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("logsum: cannot write output: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(OsString::from))
    }

    fn options(args: &[&str]) -> Options {
        match parse(args) {
            Ok(Command::Run(options)) => options,
            other => panic!("expected options, got {other:?}"),
        }
    }

    #[test]
    fn defaults_match_everything() {
        let opts = options(&["a.log", "b.log"]);
        assert_eq!(opts.filter, Filter::new());
        assert!(!opts.json);
        assert_eq!(opts.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
    }

    #[test]
    fn parses_all_options_in_any_position() {
        let opts = options(&[
            "a.log",
            "--min-level",
            "warn",
            "--json",
            "--target",
            "http",
            "b.log",
        ]);
        assert_eq!(
            opts.filter,
            Filter::new().min_level(Level::Warn).target_prefix("http")
        );
        assert!(opts.json);
        assert_eq!(opts.files.len(), 2);
    }

    #[test]
    fn accepts_inline_values_and_last_wins() {
        let opts = options(&["--min-level=ERROR", "--min-level=Debug", "--target=db", "f"]);
        assert_eq!(
            opts.filter,
            Filter::new().min_level(Level::Debug).target_prefix("db")
        );
    }

    #[test]
    fn double_dash_ends_options() {
        let opts = options(&["--", "--json", "-x"]);
        assert!(!opts.json);
        assert_eq!(opts.files, [PathBuf::from("--json"), PathBuf::from("-x")]);
    }

    #[test]
    fn lone_dash_is_a_file_name() {
        assert_eq!(options(&["-"]).files, [PathBuf::from("-")]);
    }

    #[test]
    fn options_are_checked_in_order() {
        assert_eq!(
            parse(&["--bogus", "--help"]),
            Err("unknown option `--bogus`".to_owned())
        );
        assert_eq!(parse(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn reports_usage_errors() {
        assert_eq!(parse(&[]), Err("no input files".to_owned()));
        assert_eq!(parse(&["--json"]), Err("no input files".to_owned()));
        assert_eq!(parse(&["-v", "f"]), Err("unknown option `-v`".to_owned()));
        assert_eq!(
            parse(&["f", "--min-level"]),
            Err("option `--min-level` requires a value".to_owned())
        );
        assert_eq!(
            parse(&["f", "--target"]),
            Err("option `--target` requires a value".to_owned())
        );
        assert_eq!(
            parse(&["--json=1", "f"]),
            Err("option `--json` does not take a value".to_owned())
        );
        assert!(
            parse(&["--min-level", "loud", "f"])
                .unwrap_err()
                .contains("unknown level `loud`")
        );
    }
}
