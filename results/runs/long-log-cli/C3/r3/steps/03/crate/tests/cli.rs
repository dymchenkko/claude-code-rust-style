//! End-to-end tests running the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 9ms
2026-11-21T10:00:02Z DEBUG db.pool: checkout
2026-11-21T10:00:03Z WARN db.pool: pool nearly exhausted

2026-11-21T10:00:04Z ERROR db.pool: connection refused
this line is malformed
";

const OTHER: &str = "\
2026-11-21T11:00:00Z INFO http.client: GET /health
2026-11-21T11:00:01Z ERROR http.server: upstream timeout
";

/// Writes `contents` to a file unique to `name` and returns its path.
fn fixture(name: &str, contents: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout_of(args: &[&str]) -> String {
    let output = run(args);
    assert!(
        output.status.success(),
        "logsum {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn assert_usage_error(args: &[&str], reason: &str) {
    let output = run(args);
    assert_eq!(output.status.code(), Some(2), "logsum {args:?}");
    assert!(output.stdout.is_empty(), "logsum {args:?} wrote to stdout");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains(reason),
        "stderr {stderr:?} should contain {reason:?}"
    );
    assert!(
        stderr.contains("usage: logsum"),
        "stderr {stderr:?} should show usage"
    );
}

#[test]
fn prints_text_summary() {
    let sample = fixture("text_summary.log", SAMPLE);
    assert_eq!(
        stdout_of(&[sample.to_str().unwrap()]),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
    );
}

#[test]
fn prints_json_summary() {
    let sample = fixture("json_summary.log", SAMPLE);
    assert_eq!(
        stdout_of(&["--json", sample.to_str().unwrap()]),
        "{\"total\":5,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":1,\"error\":1}\n"
    );
}

#[test]
fn combines_several_files() {
    let a = fixture("combine_a.log", SAMPLE);
    let b = fixture("combine_b.log", OTHER);
    assert_eq!(
        stdout_of(&[a.to_str().unwrap(), b.to_str().unwrap()]),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn min_level_filters_but_keeps_malformed() {
    let sample = fixture("min_level.log", SAMPLE);
    assert_eq!(
        stdout_of(&["--min-level", "warn", sample.to_str().unwrap()]),
        "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n"
    );
}

#[test]
fn target_filters_by_prefix() {
    let a = fixture("target_a.log", SAMPLE);
    let b = fixture("target_b.log", OTHER);
    assert_eq!(
        stdout_of(&[
            "--json",
            "--target",
            "http.",
            a.to_str().unwrap(),
            b.to_str().unwrap()
        ]),
        "{\"total\":4,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":3,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn usage_errors_exit_with_code_2() {
    let sample = fixture("usage.log", SAMPLE);
    let sample = sample.to_str().unwrap();
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--bogus", sample], "unknown flag `--bogus`");
    assert_usage_error(&[sample, "--min-level"], "`--min-level` needs a value");
    assert_usage_error(&[sample, "--target"], "`--target` needs a value");
    assert_usage_error(&["--min-level", "loud", sample], "unknown level `loud`");
}

#[test]
fn unreadable_file_exits_with_code_1() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("does-not-exist.log");
    let output = run(&[missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("does-not-exist.log"), "{stderr}");
}
