//! The `logsum` binary; see [`logsum::cli`].

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    match logsum::cli::run(std::env::args_os().skip(1), &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("logsum: {e}");
            ExitCode::from(e.exit_code())
        }
    }
}
