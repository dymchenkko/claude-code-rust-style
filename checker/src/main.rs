//! `checker --crate DIR --task TASK.yaml [--rules RULES.yaml]` prints a JSON report.

use std::path::PathBuf;
use std::process::ExitCode;

use style_checker::config::{RulesFile, TaskConfig};

const USAGE: &str = "usage: checker --crate DIR --task TASK.yaml [--rules RULES.yaml]";

fn run() -> Result<String, String> {
    let mut crate_dir = None;
    let mut task = None;
    let mut rules = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../rules/rules.yaml"));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value\n{USAGE}"));
        match arg.as_str() {
            "--crate" => crate_dir = Some(PathBuf::from(value()?)),
            "--task" => task = Some(PathBuf::from(value()?)),
            "--rules" => rules = PathBuf::from(value()?),
            _ => return Err(format!("unknown argument {arg}\n{USAGE}")),
        }
    }
    let crate_dir = crate_dir.ok_or(USAGE)?;
    let task_path = task.ok_or(USAGE)?;
    let read = |p: &PathBuf| std::fs::read_to_string(p).map_err(|e| format!("reading {}: {e}", p.display()));
    let task: TaskConfig = serde_yaml::from_str(&read(&task_path)?).map_err(|e| format!("{}: {e}", task_path.display()))?;
    let rules: RulesFile = serde_yaml::from_str(&read(&rules)?).map_err(|e| format!("{}: {e}", rules.display()))?;
    let report = style_checker::check(&crate_dir, &task, &rules.rules)?;
    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("checker: {e}");
            ExitCode::from(2)
        }
    }
}
