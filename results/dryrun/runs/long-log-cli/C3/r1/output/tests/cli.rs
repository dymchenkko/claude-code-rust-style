//! End-to-end tests for the `logsum` binary.

mod common;

use std::path::Path;

use common::{TempDir, generated_log};
use logsum::Summary;
use std::process::{Command, Output};

const USAGE: &str = "usage: logsum [--min-level LEVEL] [--target PREFIX] [--json] FILE...";

fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .to_str()
        .unwrap()
        .to_owned()
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logsum"))
        .args(args)
        .output()
        .unwrap()
}

/// Runs successfully and returns stdout.
fn stdout_of(args: &[&str]) -> String {
    let output = run(args);
    assert!(
        output.status.success(),
        "args {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

/// Asserts bad usage: exit code 2, usage on stderr, nothing on stdout.
fn assert_usage_error(args: &[&str], reason: &str) {
    let output = run(args);
    assert_eq!(output.status.code(), Some(2), "args {args:?}");
    assert!(output.stdout.is_empty(), "args {args:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(USAGE), "args {args:?}: {stderr}");
    assert!(stderr.contains(reason), "args {args:?}: {stderr}");
}

#[test]
fn prints_text_summary() {
    let app = fixture("app.log");
    assert_eq!(
        stdout_of(&[&app]),
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn prints_json_summary() {
    let app = fixture("app.log");
    assert_eq!(
        stdout_of(&["--json", &app]),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn sums_multiple_files() {
    let (app, other) = (fixture("app.log"), fixture("other.log"));
    assert_eq!(
        stdout_of(&["--json", &app, &other]),
        "{\"total\":9,\"malformed\":2,\"trace\":1,\"debug\":1,\"info\":4,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed() {
    let app = fixture("app.log");
    let expected =
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":1,\"error\":2}\n";
    for level in ["WARN", "warn", "Warn"] {
        assert_eq!(stdout_of(&["--json", "--min-level", level, &app]), expected);
    }
    assert_eq!(stdout_of(&["--json", "--min-level=warn", &app]), expected);
}

#[test]
fn target_filters_by_prefix() {
    let (app, other) = (fixture("app.log"), fixture("other.log"));
    // `http` also matches `httpd`; `http.` does not.
    assert_eq!(
        stdout_of(&["--json", "--target", "http", &app, &other]),
        "{\"total\":6,\"malformed\":2,\"trace\":1,\"debug\":0,\"info\":3,\"warn\":1,\"error\":1}\n"
    );
    assert_eq!(
        stdout_of(&["--json", "--target=http.", &app, &other]),
        "{\"total\":5,\"malformed\":2,\"trace\":1,\"debug\":0,\"info\":2,\"warn\":1,\"error\":1}\n"
    );
}

#[test]
fn filters_combine() {
    let app = fixture("app.log");
    assert_eq!(
        stdout_of(&["--target", "http.", "--min-level", "error", &app, "--json"]),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn double_dash_ends_options() {
    let app = fixture("app.log");
    assert_eq!(
        stdout_of(&["--json", "--", &app]),
        stdout_of(&["--json", &app])
    );
    // After `--`, a flag-like argument is a file name.
    let output = run(&["--", "--json"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn help_prints_usage_to_stdout() {
    let out = stdout_of(&["--help"]);
    assert!(out.starts_with(USAGE));
    assert!(out.contains("--min-level"));
}

#[test]
fn usage_errors_exit_with_code_2() {
    let app = fixture("app.log");
    assert_usage_error(&[], "no input files");
    assert_usage_error(&["--json"], "no input files");
    assert_usage_error(&["--verbose", &app], "unknown option '--verbose'");
    assert_usage_error(&["-x", &app], "unknown option '-x'");
    assert_usage_error(&[&app, "--min-level"], "'--min-level' requires a value");
    assert_usage_error(&[&app, "--target"], "'--target' requires a value");
    assert_usage_error(&["--min-level", "NOTICE", &app], "unknown level 'NOTICE'");
    assert_usage_error(&["--min-level=", &app], "unknown level ''");
    assert_usage_error(&["--json=yes", &app], "'--json' does not take a value");
    assert_usage_error(
        &["--target", "a", "--target", "b", &app],
        "'--target' given more than once",
    );
}

#[test]
fn unreadable_file_is_reported_and_others_still_summarized() {
    let app = fixture("app.log");
    let missing = fixture("does-not-exist.log");
    let output = run(&["--json", &missing, &app]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    let mut lines = stderr.lines();
    let line = lines.next().unwrap();
    assert!(
        line.starts_with(&format!("logsum: cannot read {missing}: ")),
        "{stderr}"
    );
    assert_eq!(lines.next(), None, "{stderr}");
}

#[test]
fn every_unreadable_file_is_reported_in_argument_order() {
    let app = fixture("app.log");
    let (a, b) = (fixture("missing-a.log"), fixture("missing-b.log"));
    let output = run(&[&b, &app, &a]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(
        lines[0].starts_with(&format!("logsum: cannot read {b}: ")),
        "{stderr}"
    );
    assert!(
        lines[1].starts_with(&format!("logsum: cannot read {a}: ")),
        "{stderr}"
    );
}

#[test]
fn all_files_unreadable_prints_empty_summary() {
    let output = run(&[&fixture("missing.log")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
}

#[test]
fn many_files_are_combined() {
    let dir = TempDir::new("cli-many");
    let mut all = String::new();
    let paths: Vec<String> = (0..200)
        .map(|i| {
            let text = generated_log(i);
            all.push_str(&text);
            dir.write(&format!("{i}.log"), text)
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let mut expected = Summary::new();
    expected.add_text(&all);

    let mut args = vec!["--json"];
    args.extend(paths.iter().map(String::as_str));
    assert_eq!(stdout_of(&args), format!("{}\n", expected.to_json()));
}

#[test]
fn invalid_utf8_in_file_is_not_fatal() {
    let dir = TempDir::new("cli-utf8");
    let path = dir.write("binary.log", b"ts INFO t: caf\xE9\n\xFF\n");
    assert_eq!(
        stdout_of(&["--json", path.to_str().unwrap()]),
        "{\"total\":1,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":1,\"warn\":0,\"error\":0}\n"
    );
}
