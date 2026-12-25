//! End-to-end tests that run the `logsum` binary.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const APP_LOG: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.client: connecting
2026-11-21T10:00:02Z WARN db.pool: pool nearly exhausted

2026-11-21T10:00:03Z ERROR db.pool: connection refused
oops, not a log line
";

const WORKER_LOG: &str = "\
2026-11-21T10:05:00Z INFO worker: job started\r
2026-11-21T10:05:01Z INFO http.server: request served in 3ms\r
2026-11-21T10:05:02Z ERROR worker: job failed\r
";

/// A temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("logsum-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).expect("write temp file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn logsum<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .expect("run logsum")
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).expect("stderr is UTF-8")
}

fn setup() -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new();
    let app = dir.file("app.log", APP_LOG);
    let worker = dir.file("worker.log", WORKER_LOG);
    (dir, app, worker)
}

fn assert_usage_error(output: &Output) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    assert!(output.stdout.is_empty());
    let err = stderr(output);
    assert!(err.starts_with("logsum: "), "{err}");
    assert!(err.contains("usage: logsum"), "{err}");
}

#[test]
fn summarizes_one_file() {
    let (_dir, app, _) = setup();
    let output = logsum([&app]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 4\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 1\nwarn: 1\nerror: 1\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn combines_several_files() {
    let (_dir, app, worker) = setup();
    let output = logsum([&app, &worker]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn json_output() {
    let (_dir, app, worker) = setup();
    let output = logsum([app.as_os_str(), worker.as_os_str(), "--json".as_ref()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed() {
    let (_dir, app, worker) = setup();
    for level in ["WARN", "warn"] {
        let output = logsum([
            "--min-level".as_ref(),
            level.as_ref(),
            app.as_os_str(),
            worker.as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            stdout(&output),
            "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n"
        );
    }
}

#[test]
fn target_filters_by_prefix() {
    let (_dir, app, worker) = setup();
    let output = logsum([
        "--target".as_ref(),
        "http.".as_ref(),
        "--json".as_ref(),
        app.as_os_str(),
        worker.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":2,\"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn filters_combine() {
    let (_dir, app, worker) = setup();
    let output = logsum([
        "--target=db".as_ref(),
        "--min-level=error".as_ref(),
        app.as_os_str(),
        worker.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 1\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 1\n"
    );
}

#[test]
fn empty_file() {
    let dir = TempDir::new();
    let empty = dir.file("empty.log", "");
    let output = logsum([&empty]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn usage_errors_exit_with_2() {
    let (_dir, app, _) = setup();
    let app = app.to_str().expect("temp path is UTF-8");
    assert_usage_error(&logsum::<[&str; 0], &str>([]));
    assert_usage_error(&logsum(["--json"]));
    assert_usage_error(&logsum(["--verbose", app]));
    assert_usage_error(&logsum([app, "--min-level"]));
    assert_usage_error(&logsum([app, "--target"]));
    assert_usage_error(&logsum(["--min-level", "fatal", app]));
}

#[test]
fn unreadable_files_are_reported_and_the_rest_summarized() {
    let (dir, app, worker) = setup();
    let missing = dir.0.join("missing.log");
    let output = logsum([
        app.as_os_str(),
        missing.as_os_str(),
        dir.0.as_os_str(), // a directory: opens on some systems but cannot be read
        worker.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
    let err: Vec<&str> = stderr(&output).lines().collect();
    assert_eq!(err.len(), 2, "{err:?}");
    assert!(
        err[0].starts_with(&format!("logsum: cannot read {}: ", missing.display())),
        "{err:?}"
    );
    assert!(
        err[1].starts_with(&format!("logsum: cannot read {}: ", dir.0.display())),
        "{err:?}"
    );
}

#[test]
fn all_files_unreadable_still_prints_empty_summary() {
    let dir = TempDir::new();
    let output = logsum([dir.0.join("a.log"), dir.0.join("b.log")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
    assert_eq!(stderr(&output).lines().count(), 2);
}

#[test]
fn many_files_are_combined() {
    let dir = TempDir::new();
    let paths: Vec<PathBuf> = (0..200)
        .map(|i| {
            let text = format!("t INFO a: {i}\nt ERROR b: {i}\nbroken {i}\n\n");
            dir.file(&format!("{i}.log"), &text)
        })
        .collect();
    let output = logsum(&paths);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "total: 400\nmalformed: 200\ntrace: 0\ndebug: 0\ninfo: 200\nwarn: 0\nerror: 200\n"
    );
}

#[test]
fn help_goes_to_stdout() {
    let output = logsum(["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("usage: logsum"));
}
