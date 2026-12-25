//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z DEBUG http.client: connecting
2026-11-21T10:00:03Z WARN db: slow query

this line is malformed
2026-11-21T10:00:04Z ERROR db: connection lost
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z TRACE worker: tick
2026-11-21T11:00:01Z INFO worker: job done
2026-11-21T11:00:02Z ERROR http.server: upstream timeout
2026-11-21T11:00:03Z info worker: lowercase level is malformed
";

/// Writes `contents` to a file unique to `name` and returns its path.
fn write_log(name: &str, contents: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.log"));
    fs::write(&path, contents).unwrap();
    path
}

fn logsum<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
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

fn assert_usage_error(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    assert!(output.stdout.is_empty());
    let err = stderr(output);
    assert!(err.contains(message), "stderr: {err}");
    assert!(err.contains("usage: logsum"), "stderr: {err}");
}

#[test]
fn summarizes_one_file() {
    let app = write_log("summarizes_one_file", APP_LOG);
    let output = logsum([&app]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n",
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn summarizes_several_files() {
    let app = write_log("summarizes_several_files_app", APP_LOG);
    let worker = write_log("summarizes_several_files_worker", WORKER_LOG);
    let output = logsum([&app, &worker]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn prints_json() {
    let app = write_log("prints_json", APP_LOG);
    let output = logsum([app.as_os_str(), "--json".as_ref()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "{\"total\":5,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":1,\"error\":1}\n",
    );
}

#[test]
fn filters_by_min_level_case_insensitively() {
    let app = write_log("filters_by_min_level_app", APP_LOG);
    let worker = write_log("filters_by_min_level_worker", WORKER_LOG);
    for level in ["WARN", "warn"] {
        let output = logsum([
            "--min-level".as_ref(),
            level.as_ref(),
            app.as_os_str(),
            worker.as_os_str(),
        ]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        assert_eq!(
            stdout(&output),
            "total: 3\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n",
        );
    }
}

#[test]
fn filters_by_target_prefix() {
    let app = write_log("filters_by_target_prefix_app", APP_LOG);
    let worker = write_log("filters_by_target_prefix_worker", WORKER_LOG);
    let output = logsum([
        "--target".as_ref(),
        "http".as_ref(),
        app.as_os_str(),
        worker.as_os_str(),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 4\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 0\nerror: 1\n",
    );
}

#[test]
fn combines_filters() {
    let app = write_log("combines_filters_app", APP_LOG);
    let worker = write_log("combines_filters_worker", WORKER_LOG);
    let output = logsum([
        "--target=http.server".as_ref(),
        "--min-level=error".as_ref(),
        "--json".as_ref(),
        app.as_os_str(),
        worker.as_os_str(),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "{\"total\":1,\"malformed\":2,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn empty_file_gives_zero_counts() {
    let empty = write_log("empty_file_gives_zero_counts", "");
    let output = logsum([&empty]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn usage_error_without_files() {
    assert_usage_error(&logsum::<[&str; 0], &str>([]), "no files given");
    assert_usage_error(&logsum(["--json"]), "no files given");
}

#[test]
fn usage_error_for_unknown_flag() {
    assert_usage_error(&logsum(["--verbose", "a.log"]), "unknown flag `--verbose`");
}

#[test]
fn usage_error_for_missing_value() {
    assert_usage_error(
        &logsum(["a.log", "--min-level"]),
        "`--min-level` requires a value",
    );
    assert_usage_error(
        &logsum(["a.log", "--target"]),
        "`--target` requires a value",
    );
}

#[test]
fn usage_error_for_unknown_level() {
    assert_usage_error(
        &logsum(["--min-level", "fatal", "a.log"]),
        "unknown level `fatal`",
    );
}

#[test]
fn usage_errors_take_precedence_over_missing_files() {
    // The arguments are checked before any file is opened.
    assert_usage_error(
        &logsum(["does-not-exist.log", "--bogus"]),
        "unknown flag `--bogus`",
    );
}

#[test]
fn missing_file_fails_with_exit_code_1() {
    let app = write_log("missing_file_fails", APP_LOG);
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-file.log");
    let output = logsum([&app, &missing]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "no partial summary is printed");
    let err = stderr(&output);
    assert!(err.starts_with("logsum: "), "stderr: {err}");
    assert!(err.contains("no-such-file.log"), "stderr: {err}");
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(["--help"]);
    assert!(output.status.success());
    assert!(stdout(&output).starts_with("usage: logsum"));
    assert!(output.stderr.is_empty());
}
