//! Tests for `cli::Args::parse`.

use std::ffi::OsString;
use std::path::PathBuf;

use logsum::cli::{Args, UsageError};
use logsum::{Filter, Level};

fn parse(args: &[&str]) -> Result<Args, UsageError> {
    Args::parse(args.iter().map(OsString::from))
}

fn usage_error(args: &[&str]) -> String {
    match parse(args) {
        Ok(parsed) => panic!("expected {args:?} to be rejected, got {parsed:?}"),
        Err(err) => err.to_string(),
    }
}

fn files(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn defaults_with_only_files() {
    let args = parse(&["a.log", "b.log"]).unwrap();
    assert_eq!(args.filter, Filter::new());
    assert!(!args.json);
    assert_eq!(args.files, files(&["a.log", "b.log"]));
}

#[test]
fn parses_all_flags() {
    let args = parse(&["--min-level", "WARN", "--target", "db.", "--json", "a.log"]).unwrap();
    assert_eq!(args.filter.min_level(), Level::Warn);
    assert_eq!(args.filter.target_prefix(), "db.");
    assert!(args.json);
    assert_eq!(args.files, files(&["a.log"]));
}

#[test]
fn min_level_is_case_insensitive() {
    for value in ["error", "Error", "ERROR"] {
        let args = parse(&["--min-level", value, "a.log"]).unwrap();
        assert_eq!(args.filter.min_level(), Level::Error, "value {value:?}");
    }
}

#[test]
fn accepts_attached_values_and_flags_after_files() {
    let args = parse(&["a.log", "--min-level=debug", "b.log", "--target=http"]).unwrap();
    assert_eq!(args.filter.min_level(), Level::Debug);
    assert_eq!(args.filter.target_prefix(), "http");
    assert_eq!(args.files, files(&["a.log", "b.log"]));
}

#[test]
fn last_repeated_flag_wins() {
    let args = parse(&["--min-level", "error", "--min-level", "info", "a.log"]).unwrap();
    assert_eq!(args.filter.min_level(), Level::Info);
}

#[test]
fn double_dash_ends_flags() {
    let args = parse(&["--", "--json", "-x.log"]).unwrap();
    assert!(!args.json);
    assert_eq!(args.files, files(&["--json", "-x.log"]));
}

#[test]
fn rejects_missing_files() {
    assert_eq!(usage_error(&[]), "no input files");
    assert_eq!(usage_error(&["--json"]), "no input files");
    assert_eq!(usage_error(&["--"]), "no input files");
}

#[test]
fn rejects_unknown_flags() {
    for flag in ["--verbose", "-j", "--json=yes", "--min_level"] {
        assert_eq!(
            usage_error(&[flag, "a.log"]),
            format!("unknown flag `{flag}`")
        );
    }
}

#[test]
fn rejects_flags_missing_their_value() {
    assert_eq!(
        usage_error(&["a.log", "--min-level"]),
        "`--min-level` needs a value"
    );
    assert_eq!(
        usage_error(&["a.log", "--target"]),
        "`--target` needs a value"
    );
}

#[test]
fn rejects_unknown_level() {
    let message = usage_error(&["--min-level", "fatal", "a.log"]);
    assert!(message.contains("unknown level `fatal`"), "{message}");
}

#[cfg(unix)]
#[test]
fn non_utf8_file_names_are_kept() {
    use std::os::unix::ffi::OsStringExt;
    let name = OsString::from_vec(b"caf\xe9.log".to_vec());
    let args = Args::parse([name.clone()]).unwrap();
    assert_eq!(args.files, [PathBuf::from(name)]);
}
