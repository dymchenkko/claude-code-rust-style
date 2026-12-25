//! The `logsum` binary: a thin wrapper around [`logsum::cli::run`].

use std::env;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let code = logsum::cli::run(
        env::args_os().skip(1),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    );
    ExitCode::from(code)
}
