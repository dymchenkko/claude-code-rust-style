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
fn unreadable_files_are_reported_and_the_rest_summarized() {
    let app = write_log("unreadable-app.log", APP_LOG);
    let worker = write_log("unreadable-worker.log", WORKER_LOG);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tests");
    let output = logsum(&[
        "/definitely/not/first.log",
        app.to_str().unwrap(),
        dir.to_str().unwrap(),
        worker.to_str().unwrap(),
        "/definitely/not/last.log",
    ]);

    assert_eq!(output.status.code(), Some(1));
    // Same as summarizing the two readable files on their own.
    assert_eq!(
        stdout(&output),
        "total: 8\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    let errors: Vec<_> = stderr(&output).lines().collect();
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(errors[0].starts_with("logsum: cannot read /definitely/not/first.log: "));
    assert!(errors[1].starts_with(&format!("logsum: cannot read {}: ", dir.display())));
    assert!(errors[2].starts_with("logsum: cannot read /definitely/not/last.log: "));
}

#[test]
fn only_unreadable_files_still_prints_empty_summary() {
    let output = logsum(&["--json", "/definitely/not/here.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
    assert!(stderr(&output).starts_with("logsum: cannot read /definitely/not/here.log: "));
}

#[test]
fn combines_hundreds_of_files() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tests-many");
    fs::create_dir_all(&dir).unwrap();
    let paths: Vec<String> = (0..300)
        .map(|i| {
            let path = dir.join(format!("{i}.log"));
            let contents = if i % 2 == 0 { APP_LOG } else { WORKER_LOG };
            fs::write(&path, contents).unwrap();
            path.to_str().unwrap().to_owned()
        })
        .collect();
    let mut args: Vec<&str> = vec!["--json"];
    args.extend(paths.iter().map(String::as_str));

    // 150 copies of each file: app has 5 records + 1 malformed, worker has 3 records.
    assert_success(
        &logsum(&args),
        "{\"total\":1200,\"malformed\":150,\"trace\":150,\"debug\":150,\"info\":450,\"warn\":150,\"error\":300}\n",
    );
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum "));
    assert_eq!(stderr(&output), "");
}
