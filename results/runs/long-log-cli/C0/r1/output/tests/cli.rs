//! End-to-end tests that run the `logsum` binary.

use std::process::{Command, Output};

fn logsum(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
        .args(args)
        .output()
        .expect("failed to run logsum")
}

fn stdout_of(args: &[&str]) -> String {
    let out = logsum(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    String::from_utf8(out.stdout).unwrap()
}

fn assert_usage_error(args: &[&str], expected: &str) {
    let out = logsum(args);
    assert_eq!(out.status.code(), Some(2), "{args:?}");
    assert!(out.stdout.is_empty(), "{args:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains(expected), "{args:?}: {stderr}");
    assert!(stderr.contains("usage: logsum"), "{args:?}: {stderr}");
}

#[test]
fn summarizes_one_file() {
    assert_eq!(
        stdout_of(&["app.log"]),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn json_output() {
    assert_eq!(
        stdout_of(&["--json", "app.log"]),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn combines_several_files() {
    assert_eq!(
        stdout_of(&["app.log", "worker.log"]),
        "total: 10\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 4\nwarn: 1\nerror: 3\n"
    );
}

#[test]
fn min_level_filter_keeps_malformed_count() {
    assert_eq!(
        stdout_of(&["--min-level", "warn", "app.log", "worker.log"]),
        "total: 4\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 3\n"
    );
}

#[test]
fn target_filter_keeps_malformed_count() {
    assert_eq!(
        stdout_of(&["--target", "http.", "app.log", "worker.log"]),
        "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 0\nerror: 1\n"
    );
}

#[test]
fn combined_filters() {
    assert_eq!(
        stdout_of(&["--json", "--target=http", "--min-level=INFO", "app.log"]),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":2,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn usage_errors_exit_2() {
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--frobnicate", "app.log"], "unknown option");
    assert_usage_error(&["app.log", "--min-level"], "requires a value");
    assert_usage_error(&["app.log", "--target"], "requires a value");
    assert_usage_error(&["--min-level", "loud", "app.log"], "unknown level");
}

#[test]
fn unreadable_files_are_reported_and_skipped() {
    let out = logsum(&[
        "missing-1.log",
        "app.log",
        ".",
        "worker.log",
        "missing-2.log",
    ]);
    assert_eq!(out.status.code(), Some(1));
    // The readable files are still summarized together.
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "total: 10\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 4\nwarn: 1\nerror: 3\n"
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 3, "{stderr}");
    // Reported in command-line order, whatever order the threads finish in.
    assert!(
        lines[0].starts_with("logsum: cannot read missing-1.log: "),
        "{stderr}"
    );
    assert!(lines[1].starts_with("logsum: cannot read .: "), "{stderr}");
    assert!(
        lines[2].starts_with("logsum: cannot read missing-2.log: "),
        "{stderr}"
    );
}

#[test]
fn only_unreadable_files_prints_empty_summary_and_exits_1() {
    let out = logsum(&["--json", "nope.log"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("logsum: cannot read nope.log: ")
    );
}

#[test]
fn many_files_in_parallel() {
    // 300 copies of each fixture: totals are exactly 300 times the single-file totals.
    let mut args = vec!["--json"];
    for _ in 0..300 {
        args.push("app.log");
        args.push("worker.log");
    }
    assert_eq!(
        stdout_of(&args),
        "{\"total\":3000,\"malformed\":600,\"trace\":300,\"debug\":300,\"info\":1200,\"warn\":300,\"error\":900}\n"
    );
}

#[test]
fn help_exits_0() {
    let out = stdout_of(&["--help"]);
    assert!(out.contains("usage: logsum"));
}
