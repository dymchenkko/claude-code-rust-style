//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: connecting
2026-11-21T10:00:02Z WARN http.server: slow request

2026-11-21T10:00:03Z ERROR db: connection lost
not a log line
2026-11-21T10:00:04Z INFO db: reconnected
2026-11-21T10:00:05Z TRACE db.pool: checkout
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z ERROR worker: job failed
2026-11-21T11:00:01Z INFO http.server: request served in 3ms
2026-11-21T11:00:02Z info worker: lowercase is malformed
";

/// Writes `contents` to a fresh file in a per-test directory.
fn write_file(test: &str, name: &str, contents: &[u8]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn logsum(args: &[&str], files: &[&PathBuf]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .args(files)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> &str {
    std::str::from_utf8(&out.stdout).unwrap()
}

fn stderr(out: &Output) -> &str {
    std::str::from_utf8(&out.stderr).unwrap()
}

fn assert_usage_error(out: &Output, expected: &str) {
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(out));
    assert!(out.stdout.is_empty(), "stdout: {}", stdout(out));
    assert!(stderr(out).contains(expected), "stderr: {}", stderr(out));
    assert!(
        stderr(out).contains("usage: logsum"),
        "stderr: {}",
        stderr(out)
    );
}

#[test]
fn summarizes_one_file() {
    let app = write_file("one_file", "app.log", APP_LOG.as_bytes());
    let out = logsum(&[], &[&app]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "total: 6\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 2\nwarn: 1\nerror: 1\n"
    );
    assert!(out.stderr.is_empty());
}

#[test]
fn combines_several_files() {
    let app = write_file("several", "app.log", APP_LOG.as_bytes());
    let worker = write_file("several", "worker.log", WORKER_LOG.as_bytes());
    let out = logsum(&[], &[&app, &worker]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn json_output() {
    let app = write_file("json", "app.log", APP_LOG.as_bytes());
    let worker = write_file("json", "worker.log", WORKER_LOG.as_bytes());
    let out = logsum(&["--json"], &[&app, &worker]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "{\"total\":8,\"malformed\":2,\"trace\":1,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filter_is_case_insensitive_and_keeps_malformed() {
    let app = write_file("min_level", "app.log", APP_LOG.as_bytes());
    let expected = "total: 2\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 1\n";
    for level in ["WARN", "warn", "Warn"] {
        let out = logsum(&["--min-level", level], &[&app]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(stdout(&out), expected, "level {level}");
    }
}

#[test]
fn target_prefix_filter() {
    let app = write_file("target", "app.log", APP_LOG.as_bytes());
    let out = logsum(&["--target", "http"], &[&app]);
    assert_eq!(
        stdout(&out),
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 1\nwarn: 1\nerror: 0\n"
    );
    // "db" also matches "db.pool".
    let out = logsum(&["--target", "db"], &[&app]);
    assert_eq!(
        stdout(&out),
        "total: 3\nmalformed: 1\ntrace: 1\ndebug: 0\ninfo: 1\nwarn: 0\nerror: 1\n"
    );
}

#[test]
fn filters_combine() {
    let app = write_file("combine", "app.log", APP_LOG.as_bytes());
    let worker = write_file("combine", "worker.log", WORKER_LOG.as_bytes());
    let out = logsum(
        &["--json", "--min-level", "info", "--target", "http.server"],
        &[&app, &worker],
    );
    assert_eq!(
        stdout(&out),
        "{\"total\":3,\"malformed\":2,\"trace\":0,\"debug\":0,\"info\":2,\"warn\":1,\"error\":0}\n"
    );
}

#[test]
fn tolerates_crlf_and_invalid_utf8() {
    let mut bytes = b"ts INFO a: ok\r\nts WARN a: bad byte \xff here\r\n\xfe\xff\r\n".to_vec();
    bytes.extend_from_slice(b"ts ERROR b: no final newline");
    let file = write_file("encoding", "mixed.log", &bytes);
    let out = logsum(&["--json"], &[&file]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":1,\"error\":1}\n"
    );
}

#[test]
fn empty_file() {
    let file = write_file("empty", "empty.log", b"");
    let out = logsum(&[], &[&file]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn no_files_is_usage_error() {
    assert_usage_error(&logsum(&[], &[]), "no input files");
    assert_usage_error(&logsum(&["--json"], &[]), "no input files");
}

#[test]
fn unknown_flag_is_usage_error() {
    let app = write_file("unknown_flag", "app.log", APP_LOG.as_bytes());
    assert_usage_error(
        &logsum(&["--verbose"], &[&app]),
        "unknown option '--verbose'",
    );
}

#[test]
fn missing_value_is_usage_error() {
    let app = write_file("missing_value", "app.log", APP_LOG.as_bytes());
    let out = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .arg(&app)
        .arg("--min-level")
        .output()
        .unwrap();
    assert_usage_error(&out, "option '--min-level' requires a value");
    let out = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .arg(&app)
        .arg("--target")
        .output()
        .unwrap();
    assert_usage_error(&out, "option '--target' requires a value");
}

#[test]
fn unknown_level_is_usage_error() {
    let app = write_file("unknown_level", "app.log", APP_LOG.as_bytes());
    assert_usage_error(
        &logsum(&["--min-level", "FATAL"], &[&app]),
        "invalid level 'FATAL'",
    );
}

#[test]
fn unreadable_files_are_reported_and_the_rest_summarized() {
    let app = write_file("unreadable", "app.log", APP_LOG.as_bytes());
    let worker = write_file("unreadable", "worker.log", WORKER_LOG.as_bytes());
    let missing = app.with_file_name("does-not-exist.log");
    let dir = app.parent().unwrap().to_owned();
    let out = logsum(&[], &[&missing, &app, &dir, &worker]);

    assert_eq!(out.status.code(), Some(1));
    // Same counts as `combines_several_files`: only readable files count.
    assert_eq!(
        stdout(&out),
        "total: 8\nmalformed: 2\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    let lines: Vec<&str> = stderr(&out).lines().collect();
    assert_eq!(lines.len(), 2, "stderr: {}", stderr(&out));
    let prefix = format!("logsum: cannot read {}: ", missing.display());
    assert!(lines[0].starts_with(&prefix), "stderr: {}", stderr(&out));
    assert!(
        lines[0].len() > prefix.len(),
        "missing reason: {}",
        lines[0]
    );
    let prefix = format!("logsum: cannot read {}: ", dir.display());
    assert!(lines[1].starts_with(&prefix), "stderr: {}", stderr(&out));
}

#[test]
fn unreadable_file_with_json_still_prints_json() {
    let app = write_file("unreadable_json", "app.log", APP_LOG.as_bytes());
    let missing = app.with_file_name("nope.log");
    let out = logsum(&["--json"], &[&app, &missing]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout(&out),
        "{\"total\":6,\"malformed\":1,\"trace\":1,\"debug\":1,\"info\":2,\"warn\":1,\"error\":1}\n"
    );
}

#[test]
fn all_files_unreadable_prints_empty_summary() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("all_unreadable");
    let a = dir.join("a.log");
    let b = dir.join("b.log");
    let out = logsum(&[], &[&a, &b]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout(&out),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
    assert_eq!(stderr(&out).lines().count(), 2);
}

#[test]
fn many_files_are_combined() {
    // More files than any machine has cores, with errors interleaved.
    let mut paths = Vec::new();
    for i in 0..300 {
        let path = if i % 50 == 7 {
            PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("many/missing")
                .join(format!("{i}.log"))
        } else {
            let text = APP_LOG.repeat(i % 5 + 1);
            write_file("many", &format!("{i}.log"), text.as_bytes())
        };
        paths.push(path);
    }
    let readable_copies: usize = (0..300).filter(|i| i % 50 != 7).map(|i| i % 5 + 1).sum();
    let n = readable_copies as u64;

    let refs: Vec<&PathBuf> = paths.iter().collect();
    let out = logsum(&["--json"], &refs);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout(&out),
        format!(
            "{{\"total\":{},\"malformed\":{n},\"trace\":{n},\"debug\":{n},\"info\":{},\"warn\":{n},\"error\":{n}}}\n",
            6 * n,
            2 * n
        )
    );
    // Errors appear once each, in command-line order.
    let reported: Vec<&str> = stderr(&out).lines().collect();
    let expected: Vec<String> = (0..300)
        .filter(|i| i % 50 == 7)
        .map(|i| format!("logsum: cannot read {}: ", paths[i].display()))
        .collect();
    assert_eq!(reported.len(), expected.len(), "stderr: {}", stderr(&out));
    for (line, prefix) in reported.iter().zip(&expected) {
        assert!(line.starts_with(prefix), "{line} vs {prefix}");
    }
}

#[test]
fn help_goes_to_stdout() {
    let out = logsum(&["--help"], &[]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).starts_with("usage: logsum"));
}
