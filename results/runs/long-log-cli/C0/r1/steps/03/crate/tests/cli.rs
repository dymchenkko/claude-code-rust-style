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
fn missing_file_exits_1() {
    let out = logsum(&["app.log", "does-not-exist.log"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("does-not-exist.log"), "{stderr}");
}

#[test]
fn help_exits_0() {
    let out = stdout_of(&["--help"]);
    assert!(out.contains("usage: logsum"));
}
