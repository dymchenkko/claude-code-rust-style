//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: connecting

2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
2026-11-21T10:00:03Z ERROR db.query: timeout
this line is malformed
2026-11-21T10:00:04Z TRACE http.server: headers parsed
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z INFO worker: job started
2026-11-21T11:00:01Z ERROR db.query: deadlock
2026-11-21T11:00:02Z info worker: lowercase level is malformed
";

/// Writes `contents` to a file named `name` in a per-test directory and
/// returns its path.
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

#[test]
fn summarizes_one_file_as_text() {
    let app = write_log("one_file", "app.log", APP_LOG);
    let output = logsum(&[app.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 5\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 1\nwarn: 1\nerror: 1\n"
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn combines_several_files() {
    let app = write_log("several_files", "app.log", APP_LOG);
    let worker = write_log("several_files", "worker.log", WORKER_LOG);
    let output = logsum(&[app.to_str().unwrap(), worker.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn prints_json_on_one_line() {
    let app = write_log("json", "app.log", APP_LOG);
    let worker = write_log("json", "worker.log", WORKER_LOG);
    let output = logsum(&["--json", app.to_str().unwrap(), worker.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":2,\"trace\":1,\"debug\":1,\"info\":2,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed_lines() {
    let app = write_log("min_level", "app.log", APP_LOG);
    let output = logsum(&["--min-level", "warn", app.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n"
    );
}

#[test]
fn target_filters_by_prefix() {
    let app = write_log("target", "app.log", APP_LOG);
    let output = logsum(&["--target", "http.", app.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 3\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 1\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn filters_combine() {
    let app = write_log("combined", "app.log", APP_LOG);
    let output = logsum(&[
        "--target",
        "http",
        "--min-level",
        "INFO",
        "--json",
        app.to_str().unwrap(),
    ]);
    assert_eq!(
        stdout(&output),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn empty_file_gives_zero_counts() {
    let empty = write_log("empty", "empty.log", "");
    let output = logsum(&[empty.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn bad_usage_exits_with_status_2() {
    let app = write_log("bad_usage", "app.log", APP_LOG);
    let app = app.to_str().unwrap();
    let cases: [&[&str]; 5] = [
        &[],
        &["--frobnicate", app],
        &[app, "--min-level"],
        &[app, "--target"],
        &["--min-level", "FATAL", app],
    ];
    for args in cases {
        let output = logsum(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert_eq!(stdout(&output), "", "args: {args:?}");
        assert!(stderr(&output).contains("usage: logsum"), "args: {args:?}");
    }
}

#[test]
fn unreadable_files_are_skipped_and_exit_with_status_1() {
    let app = write_log("unreadable", "app.log", APP_LOG);
    let worker = write_log("unreadable", "worker.log", WORKER_LOG);
    let missing_a = app.with_file_name("missing-a.log");
    let missing_b = app.with_file_name("missing-b.log");
    let output = logsum(&[
        missing_a.to_str().unwrap(),
        app.to_str().unwrap(),
        missing_b.to_str().unwrap(),
        worker.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 2\n"
    );
    let lines: Vec<&str> = stderr(&output).lines().collect();
    assert_eq!(lines.len(), 2, "stderr: {lines:?}");
    assert!(lines[0].starts_with(&format!("logsum: cannot read {}: ", missing_a.display())));
    assert!(lines[1].starts_with(&format!("logsum: cannot read {}: ", missing_b.display())));
}

#[test]
fn all_files_unreadable_prints_zero_summary_and_exits_with_status_1() {
    let dir = write_log("all_unreadable", "unused.log", "");
    let missing = dir.with_file_name("missing.log");
    let output = logsum(&["--json", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
    assert!(stderr(&output).starts_with("logsum: cannot read "));
}

#[test]
fn many_files_give_the_same_result_as_one_combined_file() {
    let mut combined = String::new();
    let mut paths = Vec::new();
    for i in 0..200 {
        let text = if i % 2 == 0 { APP_LOG } else { WORKER_LOG };
        combined.push_str(text);
        paths.push(write_log("many_files", &format!("{i}.log"), text));
    }
    let combined = write_log("many_files_combined", "all.log", &combined);

    let mut args: Vec<&str> = vec!["--json"];
    args.extend(paths.iter().map(|p| p.to_str().unwrap()));
    let parallel = logsum(&args);
    let sequential = logsum(&["--json", combined.to_str().unwrap()]);

    assert_eq!(parallel.status.code(), Some(0));
    assert_eq!(stdout(&parallel), stdout(&sequential));
    assert_eq!(
        stdout(&parallel),
        "{\"total\":700,\"malformed\":200,\"trace\":100,\"debug\":100,\"info\":200,\"warn\":100,\"error\":200}\n"
    );
}
