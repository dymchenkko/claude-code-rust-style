//! `logsum`: summarize application log files.
//!
//! See [`logsum::cli`] for the accepted arguments. Exit codes: 0 on success,
//! 1 if a file cannot be read or output cannot be written, 2 on bad usage.

use std::fs::File;
use std::io::{self, BufReader, Write};
use std::process::ExitCode;

use logsum::Summary;
use logsum::cli::{Args, USAGE};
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

    let mut summary = Summary::with_filter(args.filter);
    for path in &args.files {
        let result = File::open(path).and_then(|file| summary.add_reader(BufReader::new(file)));
        if let Err(err) = result {
            eprintln!("logsum: {}: {err}", path.display());
            return ExitCode::FAILURE;
        }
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
    ExitCode::SUCCESS
}
