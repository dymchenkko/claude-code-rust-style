//! Tests for the `logsum` command line.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use logsum::cli::{self, EXIT_FAILURE, EXIT_SUCCESS, EXIT_USAGE};

/// Seven records (debug 1, info 3, warn 1, error 2) and one malformed line.
const SAMPLE: &str = "\
2026-11-21T10:00:00Z INFO http.server: request served in 12ms
2026-11-21T10:00:01Z INFO http.server: request served in 8ms
2026-11-21T10:00:02Z DEBUG cache: miss
2026-11-21T10:00:03Z WARN db::pool: pool nearly exhausted

2026-11-21T10:00:04Z ERROR db::pool: connection lost
2026-11-21T10:00:05Z INFO http.client: GET /health
this line is not a log record
2026-11-21T10:00:06Z ERROR http.server: handler panicked
";

/// Writes `contents` to a file unique to `name` and returns its path.
fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}.log"));
    fs::write(&path, contents).unwrap();
    path
}

struct Output {
    status: u8,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str]) -> Output {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let status = cli::run(args, &mut stdout, &mut stderr);
    Output {
        status,
        stdout: String::from_utf8(stdout).unwrap(),
        stderr: String::from_utf8(stderr).unwrap(),
    }
}

fn run_sample(name: &str, flags: &[&str]) -> Output {
    let path = temp_file(name, SAMPLE.as_bytes());
    let mut args = flags.to_vec();
    args.push(path.to_str().unwrap());
    run(&args)
}

fn assert_usage_error(out: &Output, reason: &str) {
    assert_eq!(out.status, EXIT_USAGE);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.contains(reason),
        "stderr {:?} lacks {reason:?}",
        out.stderr
    );
    assert!(
        out.stderr.contains(cli::USAGE),
        "stderr {:?} lacks usage",
        out.stderr
    );
}

#[test]
fn prints_text_report() {
    let out = run_sample("text", &[]);
    assert_eq!(out.status, EXIT_SUCCESS);
    assert_eq!(out.stderr, "");
    assert_eq!(
        out.stdout,
        "total: 7\nmalformed: 1\ntrace: 0\ndebug: 1\ninfo: 3\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn prints_json_report() {
    let out = run_sample("json", &["--json"]);
    assert_eq!(out.status, EXIT_SUCCESS);
    assert_eq!(
        out.stdout,
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );
}

#[test]
fn min_level_filters_records_but_not_malformed() {
    let out = run_sample("min-level", &["--min-level", "WARN"]);
    assert_eq!(
        out.stdout,
        "total: 3\nmalformed: 1\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 1\nerror: 2\n"
    );
}

#[test]
fn min_level_is_case_insensitive() {
    let upper = run_sample("level-upper", &["--min-level", "ERROR"]);
    for spelling in ["error", "Error", "eRrOr"] {
        let out = run_sample(&format!("level-{spelling}"), &["--min-level", spelling]);
        assert_eq!(out.status, EXIT_SUCCESS);
        assert_eq!(out.stdout, upper.stdout, "spelling {spelling}");
    }
}

#[test]
fn target_prefix_filters_records_but_not_malformed() {
    let out = run_sample("target", &["--target", "http.", "--json"]);
    assert_eq!(
        out.stdout,
        "{\"total\":4,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":3,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn filters_combine() {
    let out = run_sample(
        "combined",
        &["--target", "http.server", "--min-level", "info", "--json"],
    );
    assert_eq!(
        out.stdout,
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":2,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn options_accept_inline_values_and_any_position() {
    let path = temp_file("inline", SAMPLE.as_bytes());
    let path = path.to_str().unwrap();
    let separate = run(&["--min-level", "warn", "--target", "db", path]);
    let inline = run(&[path, "--target=db", "--min-level=warn"]);
    assert_eq!(inline.status, EXIT_SUCCESS);
    assert_eq!(inline.stdout, separate.stdout);
    assert!(inline.stdout.starts_with("total: 2\n"));
}

#[test]
fn sums_counts_over_several_files() {
    let a = temp_file("multi-a", b"t INFO a: x\nbad\n");
    let b = temp_file("multi-b", b"t ERROR b: y\nt INFO c: z\n");
    let out = run(&["--json", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(
        out.stdout,
        "{\"total\":3,\"malformed\":1,\"trace\":0,\"debug\":0,\"info\":2,\"warn\":0,\"error\":1}\n"
    );
}

#[test]
fn double_dash_ends_options() {
    let path = temp_file("dash", b"t INFO a: x\n");
    let out = run(&["--", path.to_str().unwrap()]);
    assert_eq!(out.status, EXIT_SUCCESS);
    let out = run(&["--", "--json"]);
    assert_eq!(
        out.status, EXIT_FAILURE,
        "`--json` after `--` is a file name"
    );
    assert!(out.stderr.contains("--json"));
}

#[test]
fn empty_file_gives_zero_counts() {
    let path = temp_file("empty", b"");
    let out = run(&["--json", path.to_str().unwrap()]);
    assert_eq!(
        out.stdout,
        "{\"total\":0,\"malformed\":0,\"trace\":0,\"debug\":0,\"info\":0,\"warn\":0,\"error\":0}\n"
    );
}

#[test]
fn rejects_missing_files() {
    assert_usage_error(&run(&[]), "no input files");
    assert_usage_error(&run(&["--json"]), "no input files");
}

#[test]
fn rejects_unknown_options() {
    assert_usage_error(&run(&["--verbose", "f"]), "unknown option `--verbose`");
    assert_usage_error(&run(&["-j", "f"]), "unknown option `-j`");
    assert_usage_error(&run(&["--json=yes", "f"]), "`--json` does not take a value");
}

#[test]
fn rejects_options_missing_their_value() {
    assert_usage_error(
        &run(&["f", "--min-level"]),
        "`--min-level` requires a value",
    );
    assert_usage_error(&run(&["f", "--target"]), "`--target` requires a value");
}

#[test]
fn rejects_unknown_level() {
    assert_usage_error(
        &run(&["--min-level", "fatal", "f"]),
        "unknown level `fatal`",
    );
    assert_usage_error(&run(&["--min-level=", "f"]), "unknown level ``");
}

#[test]
fn unreadable_files_are_reported_and_skipped() {
    let good = temp_file("unreadable-good", SAMPLE.as_bytes());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let missing = dir.join("does-not-exist.log");
    let (good, missing, dir) = (
        good.to_str().unwrap(),
        missing.to_str().unwrap(),
        dir.to_str().unwrap(),
    );

    let out = run(&["--json", missing, good, dir]);
    assert_eq!(out.status, EXIT_FAILURE);
    // The report covers the readable file only.
    assert_eq!(out.stdout, run(&["--json", good]).stdout);
    // One line per unreadable file, in command-line order.
    let lines: Vec<&str> = out.stderr.lines().collect();
    assert_eq!(lines.len(), 2, "stderr: {:?}", out.stderr);
    assert!(lines[0].starts_with(&format!("logsum: cannot read {missing}: ")));
    assert!(lines[1].starts_with(&format!("logsum: cannot read {dir}: ")));
}

#[test]
fn all_files_unreadable_prints_empty_report() {
    let out = run(&["/no/such/a.log", "/no/such/b.log"]);
    assert_eq!(out.status, EXIT_FAILURE);
    assert_eq!(
        out.stdout,
        "total: 0\nmalformed: 0\ntrace: 0\ndebug: 0\ninfo: 0\nwarn: 0\nerror: 0\n"
    );
    assert_eq!(out.stderr.lines().count(), 2);
}

#[test]
fn many_files_combine_into_one_report() {
    let paths: Vec<PathBuf> = (0..50)
        .map(|i| temp_file(&format!("many-{i}"), SAMPLE.as_bytes()))
        .collect();
    let mut args = vec!["--json"];
    args.extend(paths.iter().map(|p| p.to_str().unwrap()));
    let out = run(&args);
    assert_eq!(out.status, EXIT_SUCCESS);
    assert_eq!(
        out.stdout,
        "{\"total\":350,\"malformed\":50,\"trace\":0,\"debug\":50,\"info\":150,\"warn\":50,\"error\":100}\n"
    );
}

#[test]
fn help_goes_to_stdout() {
    let out = run(&["--help"]);
    assert_eq!(out.status, EXIT_SUCCESS);
    assert!(out.stdout.starts_with(cli::USAGE));
    assert_eq!(out.stderr, "");
}

/// End-to-end checks that the binary forwards arguments, output and exit status.
#[test]
fn binary_reports_and_exits() {
    let path = temp_file("binary", SAMPLE.as_bytes());
    let bin = env!("CARGO_BIN_EXE_logsum");

    let ok = Command::new(bin).arg("--json").arg(&path).output().unwrap();
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(ok.stdout).unwrap(),
        "{\"total\":7,\"malformed\":1,\"trace\":0,\"debug\":1,\"info\":3,\"warn\":1,\"error\":2}\n"
    );

    let usage = Command::new(bin).output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    assert!(usage.stdout.is_empty());
    assert!(
        String::from_utf8(usage.stderr)
            .unwrap()
            .contains(cli::USAGE)
    );

    let missing = Command::new(bin)
        .arg(&path)
        .arg("/definitely/not/here.log")
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        String::from_utf8(missing.stdout)
            .unwrap()
            .starts_with("total: 7\n")
    );
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .starts_with("logsum: cannot read /definitely/not/here.log: ")
    );
}
