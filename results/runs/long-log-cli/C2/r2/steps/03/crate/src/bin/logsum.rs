//! The `logsum` binary: summarize application log files.

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let code = logsum::cli::run(
        std::env::args_os().skip(1),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    );
    ExitCode::from(code)
}
