//! End-to-end tests that run the `logsum` binary.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.router: matched /health
2026-11-21T10:00:02Z WARN db.pool: slow acquire

2026-11-21T10:00:03Z ERROR db.pool: connection lost
this line is malformed
2026-11-21T10:00:04Z INFO httpx: unrelated target
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z TRACE worker: tick
2026-11-21T11:00:01Z INFO http.client: GET /jobs
2026-11-21T11:00:02Z ERROR worker: job failed
2026-11-21T11:00:03Z info worker: lowercase level is malformed
";

/// Writes `contents` to a fresh file under Cargo's per-test temp directory.
fn write_log(name: &str, contents: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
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

#[track_caller]
fn assert_success(output: &Output, expected_stdout: &str) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), expected_stdout);
    assert_eq!(stderr(output), "");
}

#[track_caller]
fn assert_usage_error(args: &[&str], expected_reason: &str) {
    let output = logsum(args);
    assert_eq!(output.status.code(), Some(2), "args: {args:?}");
    assert_eq!(stdout(&output), "", "args: {args:?}");
    let err = stderr(&output);
    assert!(
        err.starts_with(&format!("logsum: {expected_reason}\n")),
        "args: {args:?}, stderr: {err}"
    );
    assert!(
        err.contains("usage: logsum "),
        "args: {args:?}, stderr: {err}"
    );
}

#[test]
fn summarizes_one_file() {
    let app = write_log("one-app.log", APP_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap()]),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n",
    );
}

#[test]
fn combines_several_files() {
    let app = write_log("several-app.log", APP_LOG);
    let worker = write_log("several-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[app.to_str().unwrap(), worker.to_str().unwrap()]),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn json_output() {
    let app = write_log("json-app.log", APP_LOG);
    let worker = write_log("json-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&["--json", app.to_str().unwrap(), worker.to_str().unwrap()]),
        "{\"total\":8,\"malformed\":2,\"trace\":1,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
    );
}

#[test]
fn min_level_filters_records_but_not_malformed_lines() {
    let app = write_log("min-app.log", APP_LOG);
    let worker = write_log("min-worker.log", WORKER_LOG);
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
fn target_prefix_filters_records_but_not_malformed_lines() {
    let app = write_log("target-app.log", APP_LOG);
    let worker = write_log("target-worker.log", WORKER_LOG);
    // "http." matches http.server, http.router and http.client, but not httpx.
    assert_success(
        &logsum(&[
            "--target",
            "http.",
            app.to_str().unwrap(),
            worker.to_str().unwrap(),
        ]),
        "total: 3\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn filters_combine() {
    let app = write_log("combine-app.log", APP_LOG);
    let worker = write_log("combine-worker.log", WORKER_LOG);
    assert_success(
        &logsum(&[
            app.to_str().unwrap(),
            "--target=db",
            "--min-level=error",
            "--json",
            worker.to_str().unwrap(),
        ]),
        "{\"total\":1,\"malformed\":2,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn empty_file_gives_all_zeros() {
    let empty = write_log("empty.log", "");
    assert_success(
        &logsum(&[empty.to_str().unwrap()]),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn reads_stdin_for_dash() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(["--json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(WORKER_LOG.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_success(
        &output,
        "{\"total\":3,\"malformed\":1,\"trace\":1,\"debug\":0,\"info\":1,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn usage_errors_exit_with_status_2() {
    let app = write_log("usage-app.log", APP_LOG);
    let app = app.to_str().unwrap();
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", app], "unknown flag '--verbose'");
    assert_usage_error(&[app, "--min-level"], "--min-level requires a value");
    assert_usage_error(&[app, "--target"], "--target requires a value");
    assert_usage_error(&["--target", "--json", app], "--target requires a value");
    assert_usage_error(
        &["--min-level", "fatal", app],
        "unknown level \"fatal\" (expected TRACE, DEBUG, INFO, WARN or ERROR)",
    );
}

#[test]
fn unreadable_files_are_reported_and_the_rest_still_summarized() {
    let app = write_log("unreadable-app.log", APP_LOG);
    let worker = write_log("unreadable-worker.log", WORKER_LOG);
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let missing_a = tmp.join("does-not-exist-a.log");
    let missing_b = tmp.join("does-not-exist-b.log");
    let output = logsum(&[
        missing_a.to_str().unwrap(),
        app.to_str().unwrap(),
        missing_b.to_str().unwrap(),
        worker.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    // Same as summarizing just the two readable files.
    assert_eq!(
        stdout(&output),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    // One line per bad file, in command-line order.
    let err: Vec<_> = stderr(&output).lines().collect();
    assert_eq!(err.len(), 2, "stderr: {}", stderr(&output));
    for (line, path) in err.iter().zip([&missing_a, &missing_b]) {
        let prefix = format!("logsum: cannot read {}: ", path.display());
        assert!(line.starts_with(&prefix), "stderr line: {line}");
        assert!(line.len() > prefix.len(), "missing reason: {line}");
    }
}

#[test]
fn unreadable_file_with_json_output() {
    let app = write_log("unreadable-json-app.log", APP_LOG);
    let output = logsum(&["--json", app.to_str().unwrap(), env!("CARGO_TARGET_TMPDIR")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":5,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":1,\"error\":1}\n"
    );
    // A directory is not a readable log file.
    assert!(
        stderr(&output).starts_with(&format!(
            "logsum: cannot read {}: ",
            env!("CARGO_TARGET_TMPDIR")
        )),
        "stderr: {}",
        stderr(&output)
    );
}

#[test]
fn all_files_unreadable_prints_zero_summary() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nope.log");
    let output = logsum(&[missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn many_files_are_combined() {
    // More files than any machine has cores, each with a known mix.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-many");
    std::fs::create_dir_all(&dir).unwrap();
    let mut paths = Vec::new();
    for i in 0..300 {
        let path = dir.join(format!("{i:03}.log"));
        let mut text = String::new();
        for _ in 0..100 {
            text.push_str("2026-11-21T10:00:00Z INFO http.server: ok\n");
        }
        text.push_str("2026-11-21T10:00:01Z ERROR db: boom\nnot a record\n\n");
        std::fs::write(&path, text).unwrap();
        paths.push(path.to_str().unwrap().to_owned());
    }
    let args: Vec<&str> = paths.iter().map(String::as_str).collect();
    assert_success(
        &logsum(&args),
        "total: 30300\nmalformed: 300\ntrace: 0\ndebug: 0\ninfo: 30000\nwarn: 0\nerror: 300\n",
    );
}

#[test]
fn help_exits_successfully() {
    let output = logsum(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("usage: logsum "));
}
