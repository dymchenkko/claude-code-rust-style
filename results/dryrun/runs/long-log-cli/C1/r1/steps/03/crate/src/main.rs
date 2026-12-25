//! The `logsum` command: summarizes application log files.
//!
//! See [`logsum::cli`] for the implementation.

use std::env;
use std::io;
use std::process::ExitCode;

use logsum::cli::{self, Command};

fn main() -> ExitCode {
    let options = match cli::parse_args(env::args_os().skip(1)) {
        Ok(Command::Summarize(options)) => options,
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::from(cli::EXIT_SUCCESS);
        }
        Err(err) => {
            eprintln!("logsum: {err}\n{}", cli::USAGE);
            return ExitCode::from(cli::EXIT_USAGE);
        }
    };
    match cli::run(&options, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::from(cli::EXIT_SUCCESS),
        Err(err) => {
            eprintln!("logsum: {err}");
            ExitCode::from(cli::EXIT_FAILURE)
        }
    }
}
