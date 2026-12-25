//! End-to-end tests of the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const LOG_A: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z DEBUG http.client: connecting

2026-11-21T10:00:03Z WARN db: slow query
this line is malformed
";

const LOG_B: &str = "\
2026-11-21T10:00:04Z ERROR db: connection lost
2026-11-21T10:00:05Z ERROR http.server: upstream failed
2026-11-21T10:00:06Z INFO app: started
";

/// Writes `contents` to a file unique to `name` and returns its path.
fn fixture(name: &str, contents: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn logsum(args: &[&str], files: &[(&str, &str)]) -> Output {
    let paths: Vec<PathBuf> = files.iter().map(|(n, c)| fixture(n, c)).collect();
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .args(&paths)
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
fn summarizes_several_files_as_text() {
    let output = logsum(&[], &[("text_a.log", LOG_A), ("text_b.log", LOG_B)]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn json_output_is_a_single_line() {
    let output = logsum(&["--json"], &[("json_a.log", LOG_A), ("json_b.log", LOG_B)]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed() {
    let output = logsum(
        &["--min-level", "warn"],
        &[("lvl_a.log", LOG_A), ("lvl_b.log", LOG_B)],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn target_prefix_filters_records_but_not_malformed() {
    let output = logsum(
        &["--target", "http.", "--json"],
        &[("tgt_a.log", LOG_A), ("tgt_b.log", LOG_B)],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":4,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn filters_combine() {
    let output = logsum(
        &["--min-level=ERROR", "--target=http"],
        &[("both_a.log", LOG_A), ("both_b.log", LOG_B)],
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("total: 1\nmalformed: 1\n"));
}

#[test]
fn empty_file_gives_zero_counts() {
    let output = logsum(&["--json"], &[("empty.log", "")]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn bad_usage_exits_with_2() {
    let cases: &[&[&str]] = &[
        &[],
        &["--json"],
        &["--frobnicate", "x.log"],
        &["x.log", "--min-level"],
        &["x.log", "--target"],
        &["--min-level", "verbose", "x.log"],
    ];
    for args in cases {
        let output = logsum(args, &[]);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&output), "", "{args:?}");
        let err = stderr(&output);
        assert!(err.starts_with("logsum: "), "{args:?}: {err}");
        assert!(err.contains("usage: logsum"), "{args:?}: {err}");
    }
}

#[test]
fn unreadable_file_exits_with_1() {
    let output = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .arg("/nonexistent/logsum.log")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("/nonexistent/logsum.log"));
}

#[test]
fn help_goes_to_stdout() {
    let output = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .arg("--help")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum"));
}
