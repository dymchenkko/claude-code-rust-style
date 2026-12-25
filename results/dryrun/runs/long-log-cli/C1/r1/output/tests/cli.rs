//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: sending request

2026-11-21T10:00:02Z WARN app::db: slow query
this line is malformed
2026-11-21T10:00:03Z ERROR app::db: connection lost
2026-11-21T10:00:04Z INFO app::db::pool: connection reopened
";

const OTHER_LOG: &str = "\
2026-11-21T11:00:00Z ERROR http.server: handler panicked
2026-11-21T11:00:01Z INFO http.server: request served in 3ms
";

/// Writes the test logs into a fresh directory for one test and returns it.
fn log_dir(test_name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("app.log"), APP_LOG).unwrap();
    fs::write(dir.join("other.log"), OTHER_LOG).unwrap();
    dir
}

fn logsum(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .current_dir(dir)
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
    let dir = log_dir("summarizes_one_file_as_text");
    let output = logsum(&dir, &["app.log"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 5\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 2\nwarn: 1\n\
         error: 1\n"
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn combines_several_files() {
    let dir = log_dir("combines_several_files");
    let output = logsum(&dir, &["app.log", "other.log"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\n\
         error: 2\n"
    );
}

#[test]
fn prints_json_on_one_line() {
    let dir = log_dir("prints_json_on_one_line");
    let output = logsum(&dir, &["--json", "app.log", "other.log"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\
         \"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed_lines() {
    let dir = log_dir("min_level_filters_records_but_not_malformed_lines");
    let output = logsum(&dir, &["--min-level", "warn", "app.log", "other.log"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\n\
         error: 2\n"
    );
}

#[test]
fn target_filters_by_prefix() {
    let dir = log_dir("target_filters_by_prefix");
    let output = logsum(&dir, &["--target", "app::db", "app.log", "other.log"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 1\nwarn: 1\n\
         error: 1\n"
    );
}

#[test]
fn filters_combine() {
    let dir = log_dir("filters_combine");
    let output = logsum(
        &dir,
        &[
            "app.log",
            "--target",
            "http",
            "--min-level",
            "INFO",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\
         \"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn bad_usage_exits_with_code_2_and_prints_usage() {
    let dir = log_dir("bad_usage_exits_with_code_2_and_prints_usage");
    let cases: &[(&[&str], &str)] = &[
        (&[], "no files given"),
        (&["--json"], "no files given"),
        (&["--verbose", "app.log"], "unknown flag \"--verbose\""),
        (&["app.log", "--min-level"], "--min-level requires a value"),
        (&["app.log", "--target"], "--target requires a value"),
        (
            &["--min-level", "loud", "app.log"],
            "unknown level \"loud\"",
        ),
    ];
    for (args, reason) in cases {
        let output = logsum(&dir, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&output), "", "{args:?}");
        let stderr = stderr(&output);
        assert!(stderr.contains(reason), "{args:?}: {stderr}");
        assert!(stderr.contains("usage: logsum"), "{args:?}: {stderr}");
    }
}

#[test]
fn help_prints_usage_to_stdout() {
    let dir = log_dir("help_prints_usage_to_stdout");
    let output = logsum(&dir, &["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum"));
}

#[test]
fn unreadable_files_are_reported_and_the_rest_summarized() {
    let dir = log_dir("unreadable_files_are_reported_and_the_rest_summarized");
    fs::create_dir(dir.join("subdir")).unwrap();
    let output = logsum(
        &dir,
        &["missing.log", "app.log", "subdir", "other.log", "gone.log"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\n\
         error: 2\n"
    );
    let stderr: Vec<&str> = stderr(&output).lines().collect();
    assert_eq!(stderr.len(), 3, "{stderr:?}");
    assert!(stderr[0].starts_with("logsum: cannot read missing.log: "));
    assert!(stderr[1].starts_with("logsum: cannot read subdir: "));
    assert!(stderr[2].starts_with("logsum: cannot read gone.log: "));
}

#[test]
fn all_files_unreadable_prints_empty_summary_and_exits_1() {
    let dir = log_dir("all_files_unreadable_prints_empty_summary_and_exits_1");
    let output = logsum(&dir, &["--json", "missing.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\
         \"warn\":0,\"error\":0}\n"
    );
    assert!(stderr(&output).starts_with("logsum: cannot read missing.log: "));
}

#[test]
fn combines_hundreds_of_files() {
    let dir = log_dir("combines_hundreds_of_files");
    let mut args = Vec::new();
    for i in 0..300 {
        let name = format!("many-{i}.log");
        // Each file: one record per level, `i % 5` extra WARN records, and a
        // malformed line in every tenth file.
        let mut text =
            String::from("t TRACE a: m\nt DEBUG a: m\nt INFO a: m\nt WARN a: m\nt ERROR a: m\n");
        text.push_str(&"t WARN b: m\n".repeat(i % 5));
        if i % 10 == 0 {
            text.push_str("malformed\n");
        }
        fs::write(dir.join(&name), text).unwrap();
        args.push(name);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = logsum(&dir, &args);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // 300 files * 5 records, plus 60 * (0 + 1 + 2 + 3 + 4) extra WARN records.
    assert_eq!(
        stdout(&output),
        "total: 2100\nmalformed: 30\ntrace: 300\ndebug: 300\ninfo: 300\n\
         warn: 900\nerror: 300\n"
    );
}
