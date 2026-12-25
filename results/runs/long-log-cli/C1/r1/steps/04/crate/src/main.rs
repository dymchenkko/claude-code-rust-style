//! The `logsum` command-line tool. See [`logsum::cli`] for the logic.

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use logsum::cli::{self, Command, HELP, USAGE};

/// Exit code for I/O failures.
const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let options = match cli::parse_args(env::args_os().skip(1)) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => return write_stdout(HELP),
        Err(err) => {
            eprintln!("logsum: {err}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let result = cli::summarize_files(&options);
    for err in &result.errors {
        eprintln!("logsum: {err}");
    }
    let code = write_stdout(&cli::render(&result.summary, options.json));
    if result.errors.is_empty() {
        code
    } else {
        ExitCode::from(EXIT_FAILURE)
    }
}

/// Writes `text` to stdout, reporting failure (e.g. a closed pipe) through
/// the exit code instead of panicking.
fn write_stdout(text: &str) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("logsum: writing output: {err}");
            ExitCode::from(EXIT_FAILURE)
        }
    }
}
