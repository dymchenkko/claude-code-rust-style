//! `logsum` command-line entry point.

use std::process::ExitCode;
use std::thread;

use logsum::{Filter, Level, Summary};

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

#[derive(Debug)]
struct Args {
    filter: Filter,
    json: bool,
    files: Vec<String>,
}

fn parse_args(raw: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args { filter: Filter::default(), json: false, files: Vec::new() };
    let mut raw = raw.peekable();
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--json" => args.json = true,
            "--min-level" => {
                let value = raw.next().ok_or("--min-level needs a value")?;
                args.filter.min_level = Some(value.parse::<Level>().map_err(|e| e.to_string())?);
            }
            "--target" => args.filter.target_prefix = Some(raw.next().ok_or("--target needs a value")?),
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}")),
            _ => args.files.push(arg),
        }
    }
    if args.files.is_empty() {
        return Err("no files given".to_string());
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!("logsum: {problem}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let results: Vec<(String, std::io::Result<Summary>)> = thread::scope(|s| {
        let handles: Vec<_> = args
            .files
            .iter()
            .map(|path| {
                let filter = &args.filter;
                s.spawn(move || (path.clone(), std::fs::read_to_string(path).map(|t| Summary::from_text(&t, filter))))
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("worker thread panicked")).collect()
    });
    let mut total = Summary::default();
    let mut failed = false;
    for (path, result) in results {
        match result {
            Ok(summary) => total.merge(&summary),
            Err(e) => {
                eprintln!("logsum: cannot read {path}: {e}");
                failed = true;
            }
        }
    }
    if args.json {
        println!("{}", total.to_json());
    } else {
        print!("{}", total.to_text());
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
