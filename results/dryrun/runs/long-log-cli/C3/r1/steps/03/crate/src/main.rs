//! The `logsum` command-line tool: summarizes log files by level.
//!
//! Run `logsum --help` for usage. Exit codes are 0 on success, 1 if an input
//! file cannot be read, and 2 for invalid usage.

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
Summarize log files by level.

Options:
  --min-level LEVEL  only count records at LEVEL or more severe
                     (TRACE, DEBUG, INFO, WARN or ERROR; case-insensitive)
  --target PREFIX    only count records whose target starts with PREFIX
  --json             print the summary as a single line of JSON
  -h, --help         print this help

Malformed lines are always counted, whatever the filters.
Use `--` to pass file names that start with `-`.";

/// Exit code when an input file cannot be opened or read.
const EXIT_IO_ERROR: u8 = 1;

/// Exit code for invalid usage, following the common shell convention
/// (e.g. bash builtins and GNU tools) so scripts can tell it apart from
/// runtime failures.
const EXIT_USAGE: u8 = 2;

/// What the command line asks us to do.
enum Command {
    Help,
    Summarize(Options),
}

/// Validated options for a summarize run.
struct Options {
    filter: Filter,
    json: bool,
    files: Vec<PathBuf>,
}

fn main() -> ExitCode {
    let options = match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            return write_stdout(&format!("{USAGE}\n\n{HELP}"));
        }
        Err(message) => {
            eprintln!("logsum: {message}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    let summary = match summarize(&options) {
        Ok(summary) => summary,
        Err(message) => {
            eprintln!("logsum: {message}");
            return ExitCode::from(EXIT_IO_ERROR);
        }
    };

    if options.json {
        write_stdout(&summary.to_json())
    } else {
        write_stdout(&summary.to_string())
    }
}

/// Parses the arguments following the program name.
///
/// Flags may appear anywhere among the file names, and flag values may be
/// given either as the next argument or inline (`--min-level=WARN`).
/// Everything after `--` is treated as a file name.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut min_level = None;
    let mut target_prefix = None;
    let mut json = false;
    let mut files = Vec::new();

    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str() else {
            // Not valid UTF-8, so it cannot be one of our flags.
            if arg.as_encoded_bytes().starts_with(b"-") {
                return Err(format!("unknown option '{}'", arg.to_string_lossy()));
            }
            files.push(PathBuf::from(arg));
            continue;
        };

        let (name, inline_value) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (text, None),
        };

        match name {
            "--" if inline_value.is_none() => {
                files.extend(args.by_ref().map(PathBuf::from));
            }
            "-h" | "--help" if inline_value.is_none() => return Ok(Command::Help),
            "--json" => {
                if inline_value.is_some() {
                    return Err("option '--json' does not take a value".to_owned());
                }
                json = true;
            }
            "--min-level" => {
                let value = flag_value(name, inline_value, &mut args)?;
                let level = parse_level(&value)?;
                set_once(&mut min_level, level, name)?;
            }
            "--target" => {
                let value = flag_value(name, inline_value, &mut args)?;
                set_once(&mut target_prefix, value, name)?;
            }
            // A lone `-` is a file name, not an option.
            _ if text.starts_with('-') && text != "-" => {
                return Err(format!("unknown option '{text}'"));
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }

    if files.is_empty() {
        return Err("no input files".to_owned());
    }

    let mut filter = Filter::new();
    if let Some(level) = min_level {
        filter = filter.min_level(level);
    }
    if let Some(prefix) = target_prefix {
        filter = filter.target_prefix(prefix);
    }
    Ok(Command::Summarize(Options {
        filter,
        json,
        files,
    }))
}

/// Returns the value for flag `name`, either given inline or as the next argument.
fn flag_value(
    name: &str,
    inline_value: Option<&str>,
    args: &mut impl Iterator<Item = OsString>,
) -> Result<String, String> {
    if let Some(value) = inline_value {
        return Ok(value.to_owned());
    }
    let value = args
        .next()
        .ok_or_else(|| format!("option '{name}' requires a value"))?;
    value.into_string().map_err(|value| {
        format!(
            "value '{}' for option '{name}' is not valid UTF-8",
            value.to_string_lossy()
        )
    })
}

/// Parses a level name as written in logs, ignoring case.
fn parse_level(value: &str) -> Result<Level, String> {
    match value.to_ascii_uppercase().parse() {
        Ok(level) => Ok(level),
        Err(_) => Err(format!(
            "unknown level '{value}' (expected TRACE, DEBUG, INFO, WARN or ERROR)"
        )),
    }
}

/// Stores `value` in `slot`, rejecting a flag that was given more than once.
fn set_once<T>(slot: &mut Option<T>, value: T, name: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("option '{name}' given more than once"));
    }
    *slot = Some(value);
    Ok(())
}

/// Summarizes all input files into one summary using the options' filter.
fn summarize(options: &Options) -> Result<Summary, String> {
    let mut summary = Summary::with_filter(options.filter.clone());
    for path in &options.files {
        File::open(path)
            .and_then(|file| summary.add_reader(BufReader::new(file)))
            .map_err(|err| format!("cannot read '{}': {err}", path.display()))?;
    }
    Ok(summary)
}

/// Writes `text` and a newline to stdout.
///
/// A closed pipe (e.g. `logsum app.log | head -1`) is not an error.
fn write_stdout(text: &str) -> ExitCode {
    match writeln!(io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("logsum: cannot write output: {err}");
            ExitCode::from(EXIT_IO_ERROR)
        }
    }
}
