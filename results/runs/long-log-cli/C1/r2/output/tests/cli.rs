//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

const APP_LOG: &str = "\
2026-11-21T10:00:00Z DEBUG http.server: accepted connection
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.client: fetched config

2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted
this line is malformed
2026-11-21T10:00:03Z ERROR http.server: upstream timed out
";

const WORKER_LOG: &str = "\
2026-11-21T10:05:00Z INFO worker: job started
2026-11-21T10:05:09Z ERROR db.query: deadlock detected
";

/// Writes `contents` to a file unique to the calling test and returns its
/// path.
fn write_log(name: &str, contents: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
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

fn assert_usage_error(output: &Output, reason: &str) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    assert_eq!(stdout(output), "");
    assert_eq!(stderr(output), format!("logsum: {reason}\n{USAGE}\n"));
}

#[test]
fn summarizes_one_file() {
    let path = write_log("one_file.log", APP_LOG);
    let output = logsum([&path]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n",
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn combines_several_files() {
    let app = write_log("several_app.log", APP_LOG);
    let worker = write_log("several_worker.log", WORKER_LOG);
    let output = logsum([&app, &worker]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
}

#[test]
fn prints_json() {
    let app = write_log("json_app.log", APP_LOG);
    let worker = write_log("json_worker.log", WORKER_LOG);
    let output = logsum([app.as_os_str(), "--json".as_ref(), worker.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n",
    );
}

#[test]
fn min_level_filters_records_but_not_malformed_lines() {
    let path = write_log("min_level.log", APP_LOG);
    let output = logsum(["--min-level".as_ref(), "warn".as_ref(), path.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n",
    );
}

#[test]
fn target_filters_by_prefix() {
    let path = write_log("target.log", APP_LOG);
    let output = logsum(["--target=http.s".as_ref(), path.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 1\nwarn: 0\nerror: 1\n",
    );
}

#[test]
fn filters_combine() {
    let path = write_log("combined.log", APP_LOG);
    let output = logsum([
        "--target".as_ref(),
        "http".as_ref(),
        "--min-level".as_ref(),
        "INFO".as_ref(),
        "--json".as_ref(),
        path.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":2,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn empty_file() {
    let path = write_log("empty.log", "");
    let output = logsum([&path]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
}

#[test]
fn no_files_is_a_usage_error() {
    assert_usage_error(&logsum::<_, &str>([]), "no files given");
    assert_usage_error(&logsum(["--json"]), "no files given");
}

#[test]
fn unknown_flag_is_a_usage_error() {
    assert_usage_error(
        &logsum(["--verbose", "a.log"]),
        "unknown flag \"--verbose\"",
    );
}

#[test]
fn missing_value_is_a_usage_error() {
    assert_usage_error(
        &logsum(["a.log", "--min-level"]),
        "--min-level needs a value",
    );
    assert_usage_error(&logsum(["a.log", "--target"]), "--target needs a value");
}

#[test]
fn unknown_level_is_a_usage_error() {
    assert_usage_error(
        &logsum(["--min-level", "fatal", "a.log"]),
        "unknown level \"fatal\", expected one of TRACE, DEBUG, INFO, WARN or ERROR",
    );
}

#[test]
fn usage_errors_are_reported_before_reading_files() {
    // The file does not exist, but the bad flag is what gets reported.
    assert_usage_error(
        &logsum(["missing.log", "--bogus"]),
        "unknown flag \"--bogus\"",
    );
}

#[test]
fn unreadable_files_are_reported_and_skipped() {
    let app = write_log("unreadable_app.log", APP_LOG);
    let worker = write_log("unreadable_worker.log", WORKER_LOG);
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("does_not_exist.log");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let output = logsum([&missing, &app, &dir, &worker]);
    assert_eq!(output.status.code(), Some(1));
    // The readable files are still summarized.
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n",
    );
    let lines: Vec<&str> = stderr(&output).lines().collect();
    assert_eq!(lines.len(), 2, "stderr: {}", stderr(&output));
    assert!(lines[0].starts_with(&format!("logsum: cannot read {}: ", missing.display())));
    assert!(lines[1].starts_with(&format!("logsum: cannot read {}: ", dir.display())));
}

#[test]
fn json_output_still_printed_when_a_file_is_unreadable() {
    let worker = write_log("unreadable_json_worker.log", WORKER_LOG);
    let output = logsum([
        worker.as_os_str(),
        "--json".as_ref(),
        "/nonexistent/x.log".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":2,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":1}\n",
    );
}

#[test]
fn only_unreadable_files_gives_empty_summary() {
    let output = logsum(["/nonexistent/a.log", "/nonexistent/b.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n",
    );
    assert_eq!(stderr(&output).lines().count(), 2);
}

#[test]
fn many_files_are_combined() {
    let paths: Vec<PathBuf> = (0..200)
        .map(|i| {
            write_log(
                &format!("many_{i}.log"),
                if i % 2 == 0 { APP_LOG } else { WORKER_LOG },
            )
        })
        .collect();
    let output = logsum(&paths);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    // 100 copies of each log.
    assert_eq!(
        stdout(&output),
        "total: 700\nmalformed: 100\ntrace: 0\ndebug: 100\ninfo: 300\nwarn: 100\nerror: 200\n",
    );
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with(USAGE));
    assert_eq!(stderr(&output), "");
}
