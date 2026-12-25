#[macro_use]
mod support;

use std::path::PathBuf;
use std::process::Command;

use logsum::{parse_line, Level};

const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z DEBUG http.router: matched /users
2026-11-21T10:00:02Z WARN db.pool: slow checkout
this line is garbage

2026-11-21T10:00:03Z ERROR db.pool: connection refused
2026-11-21T10:00:04Z INFO http.server: request served in 9ms
2026-11-21T10:00:05Z ERROR jobs.cleanup: disk full
2026-11-21T10:00:06Z INFO jobs.cleanup: done
";

fn write_temp(name: &str, contents: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("logsum-hidden-{}-{name}", std::process::id()));
    std::fs::write(&path, contents).expect("write temp log");
    path
}

fn logsum(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_logsum")).args(args).output().expect("run logsum");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn parses_lines() {
    let _ = v!(parse_line("2026-11-21T10:00:00Z INFO http.server: hello world"));
    let _ = v!(parse_line("t ERROR a.b: "));
    let owned = String::from("t WARN x: y");
    let _ = v!(parse_line(&owned));
    for bad in ["", "t INFO", "t info a: b", "t NOTICE a: b", "t INFO a b", "t INFO a:b", "t  INFO a: b"] {
        assert!(failed!(parse_line(bad)), "expected malformed: {bad:?}");
    }
    assert!(Level::Trace < Level::Debug && Level::Debug < Level::Info && Level::Warn < Level::Error);
}

#[test]
fn text_summary() {
    let file = write_temp("text", SAMPLE);
    let (code, stdout, _) = logsum(&[file.to_str().expect("utf-8 path")]);
    assert_eq!(code, 0);
    assert_eq!(stdout, "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n");
}

#[test]
fn filters_and_json() {
    let file = write_temp("json", SAMPLE);
    let path = file.to_str().expect("utf-8 path");
    let (code, stdout, _) = logsum(&["--min-level", "warn", "--json", path]);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), r#"{"total":3,"malformed":1,"trace":0,"debug":0,"info":0,"warn":1,"error":2}"#);
    let (_, stdout, _) = logsum(&["--target", "http.", path]);
    assert!(stdout.starts_with("total: 3\nmalformed: 1\n"), "{stdout}");
}

#[test]
fn multiple_files_and_unreadable_ones() {
    let a = write_temp("multi-a", SAMPLE);
    let b = write_temp("multi-b", "t INFO x: y\n");
    let missing = std::env::temp_dir().join("logsum-hidden-missing-file.log");
    let (code, stdout, _) = logsum(&[a.to_str().expect("path"), b.to_str().expect("path")]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("total: 8\n"), "{stdout}");
    let (code, stdout, stderr) = logsum(&[a.to_str().expect("path"), missing.to_str().expect("path")]);
    assert_eq!(code, 1);
    assert!(stdout.starts_with("total: 7\n"), "{stdout}");
    assert!(stderr.contains("logsum: cannot read"), "{stderr}");
}

#[test]
fn bad_usage_exits_2() {
    let file = write_temp("usage", SAMPLE);
    let path = file.to_str().expect("path");
    assert_eq!(logsum(&[]).0, 2);
    assert_eq!(logsum(&["--bogus", path]).0, 2);
    assert_eq!(logsum(&["--min-level", "loud", path]).0, 2);
    assert_eq!(logsum(&["--min-level", "--json", path]).0, 2);
}
