//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A directory under the system temp dir, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("logsum-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn logsum(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: connecting
2026-11-21T10:00:02Z WARN db.pool: slow query

this line is malformed
2026-11-21T10:00:03Z ERROR db.pool: connection lost
";

const WORKER_LOG: &str = "\
2026-11-21T11:00:00Z INFO worker: started
2026-11-21T11:00:01Z ERROR http.server: upstream timeout
2026-11-21T11:00:02Z trace worker: lowercase level is malformed
2026-11-21T11:00:03Z INFO http.server: request served in 3ms
";

fn fixtures(name: &str) -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new(name);
    let app = dir.file("app.log", APP_LOG);
    let worker = dir.file("worker.log", WORKER_LOG);
    (dir, app, worker)
}

#[test]
fn summarizes_and_merges_several_files() {
    let (_dir, app, worker) = fixtures("merge");
    let output = logsum(&[app.as_os_str(), worker.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 2\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn json_output() {
    let (_dir, app, worker) = fixtures("json");
    let output = logsum(&["--json".as_ref(), app.as_os_str(), worker.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":2,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn filters_combine_and_malformed_lines_are_always_counted() {
    let (_dir, app, worker) = fixtures("filters");
    let output = logsum(&[
        "--min-level".as_ref(),
        "warn".as_ref(),
        "--target".as_ref(),
        "http".as_ref(),
        app.as_os_str(),
        worker.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 1\nmalformed: 2\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 1\n"
    );
}

#[test]
fn bad_usage_exits_with_code_2() {
    let (_dir, app, _worker) = fixtures("usage");
    let cases: [&[&std::ffi::OsStr]; 5] = [
        &[],
        &["--json".as_ref()],
        &["--frobnicate".as_ref(), app.as_os_str()],
        &[app.as_os_str(), "--target".as_ref()],
        &["--min-level".as_ref(), "loud".as_ref(), app.as_os_str()],
    ];
    for args in cases {
        let output = logsum(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(output.stdout.is_empty(), "args: {args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("usage: logsum"), "args: {args:?}: {stderr}");
    }
}

#[test]
fn missing_file_exits_with_code_1() {
    let (dir, app, _worker) = fixtures("missing");
    let missing = dir.0.join("nope.log");
    let output = logsum(&[app.as_os_str(), missing.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("nope.log"));
}
