//! End-to-end tests that run the `logsum` binary.

use std::path::PathBuf;
use std::process::{Command, Output};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z DEBUG app.config: loaded
2026-11-21T10:00:01Z INFO http.server: request served in 12ms
2026-11-21T10:00:02Z INFO http.server: request served in 8ms

2026-11-21T10:00:03Z WARN http.client: retrying
garbage line
";

const DB_LOG: &str = "\
2026-11-21T10:00:04Z INFO db.pool: connected
2026-11-21T10:00:05Z ERROR db.pool: connection lost
2026-11-21T10:00:06Z ERROR http.server: upstream failed
2026-11-21T10:00:07Z TRACE db.pool: ping
";

/// Writes `contents` to a fresh file under Cargo's per-test tmp dir.
fn write_log(name: &str, contents: &[u8]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

fn logs() -> (PathBuf, PathBuf) {
    (
        write_log("app.log", APP_LOG.as_bytes()),
        write_log("db.log", DB_LOG.as_bytes()),
    )
}

fn logsum(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> &str {
    std::str::from_utf8(&o.stdout).unwrap()
}

fn stderr(o: &Output) -> &str {
    std::str::from_utf8(&o.stderr).unwrap()
}

macro_rules! args {
    ($($a:expr),* $(,)?) => { &[$(std::ffi::OsStr::new(&$a)),*] };
}

#[test]
fn summarizes_multiple_files() {
    let (app, db) = logs();
    let o = logsum(args![app, db]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "total: 8\nmalformed: 1\ntrace: 1\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    assert_eq!(stderr(&o), "");
}

#[test]
fn json_output() {
    let (app, db) = logs();
    let o = logsum(args![app, "--json", db]);
    assert!(o.status.success());
    assert_eq!(
        stdout(&o),
        "{\"total\":8,\"malformed\":1,\"trace\":1,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filter_case_insensitive() {
    let (app, db) = logs();
    for level in ["WARN", "warn", "Warn"] {
        let o = logsum(args![app, db, "--min-level", level]);
        assert!(o.status.success());
        assert_eq!(
            stdout(&o),
            "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n"
        );
    }
}

#[test]
fn target_prefix_filter() {
    let (app, db) = logs();
    let o = logsum(args!["--target", "http.", app, db]);
    assert!(o.status.success());
    assert_eq!(
        stdout(&o),
        "total: 4\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 2\nwarn: 1\nerror: 1\n"
    );
}

#[test]
fn filters_combine_and_malformed_always_counted() {
    let (app, db) = logs();
    let o = logsum(args![
        "--target=http",
        "--min-level=error",
        "--json",
        app,
        db
    ]);
    assert!(o.status.success());
    assert_eq!(
        stdout(&o),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":1}\n"
    );

    let o = logsum(args!["--target", "nothing", app]);
    assert_eq!(
        stdout(&o),
        "total: 0\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn crlf_and_invalid_utf8_files() {
    let crlf = write_log("crlf.log", b"t INFO a: x\r\n\r\nt WARN a: \xff\r\nbad\r\n");
    let o = logsum(args![crlf, "--json"]);
    assert!(o.status.success());
    assert_eq!(
        stdout(&o),
        "{\"total\":2,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":1,\"error\":0}\n"
    );
}

fn assert_usage_error(o: &Output, needle: &str) {
    assert_eq!(o.status.code(), Some(2), "stderr: {}", stderr(o));
    assert_eq!(stdout(o), "");
    assert!(stderr(o).contains(needle), "stderr: {}", stderr(o));
    assert!(stderr(o).contains("usage: logsum"), "stderr: {}", stderr(o));
}

#[test]
fn usage_errors_exit_2() {
    let (app, _) = logs();
    assert_usage_error(&logsum(args![]), "no input files");
    assert_usage_error(&logsum(args!["--json"]), "no input files");
    assert_usage_error(&logsum(args!["--frobnicate", app]), "unknown option");
    assert_usage_error(&logsum(args![app, "--min-level"]), "requires a value");
    assert_usage_error(&logsum(args![app, "--target"]), "requires a value");
    assert_usage_error(&logsum(args!["--min-level", "fatal", app]), "unknown level");
}

#[test]
fn help_goes_to_stdout() {
    let o = logsum(args!["--help"]);
    assert!(o.status.success());
    assert!(stdout(&o).starts_with("usage: logsum"));
}

#[test]
fn only_unreadable_file_exits_1_with_empty_summary() {
    let o = logsum(args!["/definitely/not/here.log"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stdout(&o),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
    assert!(stderr(&o).starts_with("logsum: cannot read /definitely/not/here.log: "));
}

#[test]
fn unreadable_file_is_reported_and_others_still_summarized() {
    let (app, db) = logs();
    let missing = "/definitely/not/here.log";
    let o = logsum(args![app, missing, db]);
    assert_eq!(o.status.code(), Some(1));
    // Same summary as without the missing file.
    assert_eq!(stdout(&o), stdout(&logsum(args![app, db])));
    let err = stderr(&o);
    assert!(
        err.starts_with(&format!("logsum: cannot read {missing}: ")),
        "{err}"
    );
    assert_eq!(err.lines().count(), 1, "{err}");
}

#[test]
fn several_unreadable_files_reported_in_argument_order() {
    let (app, _) = logs();
    let o = logsum(args!["/nope/b.log", app, "/nope/a.log", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stdout(&o),
        "{\"total\":4,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":1,\"error\":0}\n"
    );
    let lines: Vec<_> = stderr(&o).lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("logsum: cannot read /nope/b.log: "));
    assert!(lines[1].starts_with("logsum: cannot read /nope/a.log: "));
}

#[test]
fn many_files_in_parallel() {
    // 200 files, each with one record per level plus a malformed line.
    let mut paths = Vec::new();
    for i in 0..200 {
        let mut text = String::new();
        for level in ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"] {
            text.push_str(&format!("t {level} file{i}: m\n"));
        }
        text.push_str("junk\n");
        paths.push(write_log(&format!("many-{i}.log"), text.as_bytes()));
    }
    let o = Command::new(env!("CARGO_BIN_EXE_logsum"))
        .arg("--json")
        .args(&paths)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "{\"total\":1000,\"malformed\":200,\"trace\":200,\"debug\":200,\"info\":200,\"warn\":200,\"error\":200}\n"
    );
}
