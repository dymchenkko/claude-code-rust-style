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
fn unreadable_file_exits_1() {
    let (app, _) = logs();
    let o = logsum(args![app, "/definitely/not/here.log"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stdout(&o), "");
    assert!(stderr(&o).contains("/definitely/not/here.log"));
}
