//! The `logsum` command-line tool; see [`logsum::cli`] for usage.

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let status = logsum::cli::run(
        std::env::args_os().skip(1),
        io::stdout().lock(),
        io::stderr(),
    );
    ExitCode::from(status)
}
