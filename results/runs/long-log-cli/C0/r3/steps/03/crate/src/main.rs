use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    logsum::cli::main(
        std::env::args_os().skip(1),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
}
