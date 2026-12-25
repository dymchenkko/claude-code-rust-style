//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: GET /health

2026-11-21T10:00:02Z WARN db.pool: slow query
2026-11-21T10:00:03Z ERROR http.server: upstream failed
this line is malformed
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z INFO worker: job started\r
2026-11-21T11:00:01Z INFO worker: job finished\r
2026-11-21T11:00:02Z ERROR db.pool: connection lost\r
2026-11-21T11:00:03Z TRACE worker: tick";

/// Writes `contents` to a file unique to the calling test.
fn log_file(name: &str, contents: &str) -> PathBuf {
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

fn stdout(output: &Output) -> &str {
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::str::from_utf8(&output.stdout).unwrap()
}

fn assert_usage_error(args: &[&str], expected: &str) {
    let output = run(args);
    assert_eq!(output.status.code(), Some(2), "{args:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(expected), "{args:?}: {stderr}");
    assert!(stderr.contains("usage: logsum"), "{args:?}: {stderr}");
}

#[test]
fn prints_text_summary_of_several_files() {
    let app = log_file("text_app.log", APP_LOG);
    let worker = log_file("text_worker.log", WORKER_LOG);
    let output = run(&[app.to_str().unwrap(), worker.to_str().unwrap()]);
    assert_eq!(
        stdout(&output),
        "total: 8\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn prints_json_summary() {
    let app = log_file("json_app.log", APP_LOG);
    let worker = log_file("json_worker.log", WORKER_LOG);
    let output = run(&["--json", app.to_str().unwrap(), worker.to_str().unwrap()]);
    assert_eq!(
        stdout(&output),
        "{\"total\":8,\"malformed\":1,\"trace\":1,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_is_case_insensitive_and_keeps_malformed() {
    let app = log_file("min_level_app.log", APP_LOG);
    for level in ["WARN", "warn", "Warn"] {
        let output = run(&["--min-level", level, app.to_str().unwrap()]);
        assert_eq!(
            stdout(&output),
            "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n",
            "{level}"
        );
    }
}

#[test]
fn target_prefix_filters_records_but_not_malformed() {
    let app = log_file("target_app.log", APP_LOG);
    let output = run(&["--target", "http.", "--json", app.to_str().unwrap()]);
    assert_eq!(
        stdout(&output),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":1,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn filters_combine() {
    let app = log_file("combined_app.log", APP_LOG);
    let worker = log_file("combined_worker.log", WORKER_LOG);
    let output = run(&[
        "--target=db",
        "--min-level=error",
        app.to_str().unwrap(),
        worker.to_str().unwrap(),
    ]);
    assert_eq!(
        stdout(&output),
        "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 1\n"
    );
}

#[test]
fn empty_file_gives_zero_counts() {
    let empty = log_file("empty.log", "");
    let output = run(&[empty.to_str().unwrap()]);
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn bad_usage_exits_with_code_2() {
    let app = log_file("usage_app.log", APP_LOG);
    let app = app.to_str().unwrap();
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", app], "unknown option `--verbose`");
    assert_usage_error(
        &[app, "--min-level"],
        "option `--min-level` requires a value",
    );
    assert_usage_error(&[app, "--target"], "option `--target` requires a value");
    assert_usage_error(&["--min-level", "loud", app], "unknown level `loud`");
}

#[test]
fn unreadable_files_are_reported_and_readable_ones_summarized() {
    let app = log_file("unreadable_app.log", APP_LOG);
    let worker = log_file("unreadable_worker.log", WORKER_LOG);
    let missing = "/nonexistent/logsum/missing.log";
    let dir = env!("CARGO_TARGET_TMPDIR");
    let output = run(&[
        missing,
        app.to_str().unwrap(),
        dir,
        worker.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap(),
        "total: 8\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(
        lines[0].starts_with(&format!("logsum: cannot read {missing}: ")),
        "{stderr}"
    );
    assert!(
        lines[1].starts_with(&format!("logsum: cannot read {dir}: ")),
        "{stderr}"
    );
}

#[test]
fn all_files_unreadable_prints_empty_summary() {
    let output = run(&["--json", "/nonexistent/logsum/a.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap(),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn many_files_are_combined() {
    let paths: Vec<_> = (0..200)
        .map(|i| log_file(&format!("many_{i}.log"), APP_LOG))
        .collect();
    let mut args = vec!["--json"];
    args.extend(paths.iter().map(|p| p.to_str().unwrap()));
    let output = run(&args);
    assert_eq!(
        stdout(&output),
        "{\"total\":800,\"malformed\":200,\"trace\":0,\"debug\":200,\"info\":200,\"warn\":200,\"error\":200}\n"
    );
}

#[test]
fn help_prints_usage_to_stdout() {
    let output = run(&["--help"]);
    assert!(stdout(&output).starts_with("usage: logsum"));
}
