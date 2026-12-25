//! End-to-end tests of the `logsum` binary.

use std::path::PathBuf;
use std::process::{Command, Output};

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn logsum(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .current_dir(data(""))
        .output()
        .expect("failed to run logsum")
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).expect("stderr is UTF-8")
}

#[track_caller]
fn assert_success(output: &Output, expected_stdout: &str) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), expected_stdout);
    assert_eq!(stderr(output), "");
}

#[track_caller]
fn assert_usage_error(args: &[&str], expected_message: &str) {
    let output = logsum(args);
    assert_eq!(output.status.code(), Some(2), "args: {args:?}");
    assert_eq!(stdout(&output), "");
    let err = stderr(&output);
    assert!(
        err.contains(expected_message),
        "args: {args:?}, stderr: {err}"
    );
    assert!(
        err.contains("usage: logsum"),
        "args: {args:?}, stderr: {err}"
    );
}

#[test]
fn summarizes_one_file_as_text() {
    assert_success(
        &logsum(&["app.log"]),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn summarizes_one_file_as_json() {
    assert_success(
        &logsum(&["--json", "app.log"]),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
    );
}

#[test]
fn combines_several_files() {
    assert_success(
        &logsum(&["app.log", "worker.log"]),
        "total: 10\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 4\nwarn: 1\nerror: 3\n",
    );
}

#[test]
fn min_level_filters_records_but_not_malformed() {
    let expected = "total: 4\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 3\n";
    for level in ["WARN", "warn", "Warn"] {
        assert_success(
            &logsum(&["--min-level", level, "app.log", "worker.log"]),
            expected,
        );
    }
}

#[test]
fn target_filters_by_prefix() {
    // `http` matches `http.server`, `http.router` and also `httpd`.
    assert_success(
        &logsum(&["--target", "http", "app.log", "worker.log"]),
        "total: 5\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 0\nerror: 1\n",
    );
    assert_success(
        &logsum(&["--target", "http.", "app.log", "worker.log"]),
        "total: 4\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 0\nerror: 1\n",
    );
}

#[test]
fn filters_combine() {
    assert_success(
        &logsum(&[
            "--json",
            "--min-level",
            "error",
            "--target",
            "http",
            "app.log",
        ]),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn no_matching_records_still_counts_malformed() {
    assert_success(
        &logsum(&["--target", "nope", "app.log"]),
        "total: 0\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn bad_usage_exits_with_code_2() {
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", "app.log"], "unknown option \"--verbose\"");
    assert_usage_error(&["app.log", "--min-level"], "missing value for --min-level");
    assert_usage_error(&["app.log", "--target"], "missing value for --target");
    assert_usage_error(
        &["--min-level", "fatal", "app.log"],
        "unknown level \"fatal\"",
    );
}

#[test]
fn missing_file_exits_with_code_1() {
    let output = logsum(&["app.log", "does-not-exist.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).starts_with("logsum: cannot read does-not-exist.log: "),
        "stderr: {}",
        stderr(&output)
    );
}

#[test]
fn help_exits_successfully() {
    let output = logsum(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum"));
}
