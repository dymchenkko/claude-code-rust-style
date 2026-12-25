//! The `logsum` command: summarizes application log files.
//!
//! All logic lives in the library; see [`logsum::cli`].

use std::env;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let status = logsum::cli::run(
        env::args_os().skip(1),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    );
    ExitCode::from(status)
}
