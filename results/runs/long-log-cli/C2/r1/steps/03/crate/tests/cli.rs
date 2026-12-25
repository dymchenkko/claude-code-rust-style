//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z DEBUG http.client: GET /health

2026-11-21T10:00:03Z WARN db.pool: pool nearly exhausted
2026-11-21T10:00:04Z ERROR db.pool: connection refused
this line is garbage
";

const WORKER_LOG: &str = "\
2026-11-21T10:00:05Z INFO worker: job started\r
2026-11-21T10:00:06Z ERROR worker: job failed\r
2026-11-21T10:00:07Z TRACE db.query: SELECT 1\r
";

/// Writes `contents` to a fresh file under Cargo's per-test temp directory.
fn write_log(name: &str, contents: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tests");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn logsum(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).unwrap()
}

fn assert_success(output: &Output, expected_stdout: &str) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), expected_stdout);
    assert_eq!(stderr(output), "");
}

fn assert_usage_error(args: &[&str], message: &str) {
    let output = logsum(args);
    assert_eq!(output.status.code(), Some(2), "args {args:?}");
    assert_eq!(stdout(&output), "", "args {args:?}");
    let err = stderr(&output);
    assert!(
        err.starts_with(&format!("logsum: {message}")),
        "args {args:?}: {err}"
    );
    assert!(err.contains("usage: logsum "), "args {args:?}: {err}");
}

#[test]
fn summarizes_one_file_as_text() {
    let app = write_log("text-app.log", APP_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap()]),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n",
    );
}

#[test]
fn combines_several_files() {
    let app = write_log("multi-app.log", APP_LOG);
    let worker = write_log("multi-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap(), worker.to_str().unwrap()]),
        "total: 8\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn prints_json_on_one_line() {
    let app = write_log("json-app.log", APP_LOG);
    let worker = write_log("json-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&["--json", app.to_str().unwrap(), worker.to_str().unwrap()]),
        "{\"total\":8,\"malformed\":1,\"trace\":1,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
    );
}

#[test]
fn min_level_filters_records_but_not_malformed_lines() {
    let app = write_log("level-app.log", APP_LOG);
    for level in ["WARN", "warn", "Warn"] {
        assert_success(
            &logsum(&["--min-level", level, app.to_str().unwrap()]),
            "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n",
        );
    }
}

#[test]
fn target_filters_by_prefix() {
    let app = write_log("target-app.log", APP_LOG);
    let worker = write_log("target-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[
            "--target",
            "db.",
            app.to_str().unwrap(),
            worker.to_str().unwrap(),
        ]),
        "total: 3\nmalformed: 1\ntrace: 1\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n",
    );
}

#[test]
fn filters_combine() {
    let app = write_log("combo-app.log", APP_LOG);
    assert_success(
        &logsum(&[
            app.to_str().unwrap(),
            "--target=http",
            "--min-level=debug",
            "--json",
        ]),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":0,\"error\":0}\n",
    );
}

#[test]
fn empty_file_gives_zero_counts() {
    let empty = write_log("empty.log", "");
    assert_success(
        &logsum(&[empty.to_str().unwrap()]),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn bad_usage_exits_with_2() {
    let app = write_log("usage-app.log", APP_LOG);
    let app = app.to_str().unwrap();
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", app], "unknown flag '--verbose'");
    assert_usage_error(&[app, "--min-level"], "--min-level requires a value");
    assert_usage_error(&[app, "--target"], "--target requires a value");
    assert_usage_error(&["--min-level", "fatal", app], "--min-level: unknown level");
}

#[test]
fn unreadable_file_exits_with_1() {
    let app = write_log("missing-app.log", APP_LOG);
    let output = logsum(&[app.to_str().unwrap(), "/definitely/not/here.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).starts_with("logsum: cannot read /definitely/not/here.log: "),
        "{}",
        stderr(&output)
    );
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum "));
    assert_eq!(stderr(&output), "");
}
