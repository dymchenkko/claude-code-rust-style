//! `logsum`: summarize application log files.
//!
//! See [`logsum::cli`] for the accepted arguments. Files are read in parallel,
//! one thread per available CPU. Exit codes: 0 on success, 1 if any file could
//! not be read (the summary of the other files is still printed) or output
//! could not be written, 2 on bad usage.

use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::thread;

use logsum::cli::{Args, USAGE};
use logsum::summarize_files;
use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

/// Exit code for bad usage, following the common convention of `getopt`-style tools.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("logsum: {err}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let (summary, errors) = summarize_files(&args.files, &args.filter, threads);
    for err in &errors {
        eprintln!("logsum: {err}");
    }

    let mut out = io::stdout().lock();
    let written = if args.json {
        summary.write_json(&mut out)
    } else {
        summary.write_text(&mut out)
    };
    if let Err(err) = written.and_then(|()| out.flush()) {
        eprintln!("logsum: cannot write output: {err}");
        return ExitCode::FAILURE;
    }

    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
