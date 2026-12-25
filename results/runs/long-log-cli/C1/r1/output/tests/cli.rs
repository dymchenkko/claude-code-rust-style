//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.client: request sent

2026-11-21T10:00:02Z DEBUG http.server: parsed headers
2026-11-21T10:00:03Z WARN db.pool: slow acquire
not a log line
2026-11-21T10:00:04Z ERROR db: connection lost
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z TRACE worker: tick
2026-11-21T11:00:01Z INFO worker: job done
2026-11-21T11:00:02Z ERROR http.server: upstream timeout
2026-11-21T11:00:03 BROKEN worker: bad level
";

/// Writes `contents` to a file unique to `test` and returns its path.
fn write_log(test: &str, name: &str, contents: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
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

fn assert_usage_error(args: &[&str], expected_message: &str) {
    let output = logsum(args);
    assert_eq!(output.status.code(), Some(2), "args: {args:?}");
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        format!(
            "logsum: {expected_message}\n\
             usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...\n"
        )
    );
}

#[test]
fn summarizes_one_file() {
    let app = write_log("summarizes_one_file", "app.log", APP_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap()]),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n",
    );
}

#[test]
fn combines_several_files() {
    let app = write_log("combines_several_files", "app.log", APP_LOG);
    let worker = write_log("combines_several_files", "worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap(), worker.to_str().unwrap()]),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn json_output() {
    let app = write_log("json_output", "app.log", APP_LOG);
    assert_success(
        &logsum(&["--json", app.to_str().unwrap()]),
        "{\"total\":5,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":1,\"error\":1}\n",
    );
}

#[test]
fn min_level_filter_keeps_malformed_count() {
    let app = write_log("min_level_filter", "app.log", APP_LOG);
    let worker = write_log("min_level_filter", "worker.log", WORKER_LOG);
    let expected = "total: 3\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n";
    for level in ["WARN", "warn", "Warn"] {
        assert_success(
            &logsum(&[
                "--min-level",
                level,
                app.to_str().unwrap(),
                worker.to_str().unwrap(),
            ]),
            expected,
        );
    }
}

#[test]
fn target_prefix_filter() {
    let app = write_log("target_prefix_filter", "app.log", APP_LOG);
    let worker = write_log("target_prefix_filter", "worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[
            app.to_str().unwrap(),
            "--target",
            "http",
            worker.to_str().unwrap(),
        ]),
        "total: 4\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 0\nerror: 1\n",
    );
}

#[test]
fn combined_filters_with_json() {
    let app = write_log("combined_filters", "app.log", APP_LOG);
    assert_success(
        &logsum(&[
            "--json",
            "--target=http.server",
            "--min-level=info",
            app.to_str().unwrap(),
        ]),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":0}\n",
    );
}

#[test]
fn empty_file() {
    let empty = write_log("empty_file", "empty.log", "");
    assert_success(
        &logsum(&[empty.to_str().unwrap()]),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn usage_errors_exit_with_code_2() {
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", "f.log"], "unknown option \"--verbose\"");
    assert_usage_error(&["f.log", "--min-level"], "--min-level requires a value");
    assert_usage_error(&["f.log", "--target"], "--target requires a value");
    assert_usage_error(
        &["--min-level", "fatal", "f.log"],
        "--min-level: unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)",
    );
}

#[test]
fn usage_error_takes_precedence_over_missing_file() {
    assert_usage_error(
        &["--min-level", "nope", "/definitely/not/here.log"],
        "--min-level: unknown level \"nope\" (expected TRACE, DEBUG, INFO, WARN or ERROR)",
    );
}

#[test]
fn unreadable_files_are_reported_and_skipped() {
    let app = write_log("unreadable_files", "app.log", APP_LOG);
    let worker = write_log("unreadable_files", "worker.log", WORKER_LOG);
    let missing = app.with_file_name("missing.log");
    let dir = app.parent().unwrap();
    let output = logsum(&[
        missing.to_str().unwrap(),
        app.to_str().unwrap(),
        dir.to_str().unwrap(),
        worker.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    // The summary of the two readable files is still printed.
    assert_eq!(
        stdout(&output),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    let lines: Vec<_> = stderr(&output).lines().collect();
    assert_eq!(lines.len(), 2, "stderr: {lines:?}");
    assert!(
        lines[0].starts_with(&format!("logsum: cannot read {}: ", missing.display())),
        "stderr: {lines:?}"
    );
    assert!(
        lines[1].starts_with(&format!("logsum: cannot read {}: ", dir.display())),
        "stderr: {lines:?}"
    );
}

#[test]
fn all_files_unreadable_prints_empty_summary() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-file.log");
    let output = logsum(&["--json", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
    assert!(stderr(&output).starts_with(&format!("logsum: cannot read {}: ", missing.display())));
}

#[test]
fn many_files_are_combined() {
    let mut paths = Vec::new();
    for i in 0..200 {
        let text = format!("t INFO svc{i}: m\nt ERROR svc: boom\n\nbroken\n");
        paths.push(write_log("many_files", &format!("{i}.log"), &text));
    }
    let args: Vec<&str> = paths.iter().map(|p| p.to_str().unwrap()).collect();
    assert_success(
        &logsum(&args),
        "total: 400\nmalformed: 200\ntrace: 0\ndebug: 0\ninfo: 200\nwarn: 0\nerror: 200\n",
    );
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum "));
    assert_eq!(stderr(&output), "");
}
