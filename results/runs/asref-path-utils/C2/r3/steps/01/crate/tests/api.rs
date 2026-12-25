//! Integration tests for the public API.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pathkit::{count_lines, has_extension, relative_to};

/// A unique temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pathkit-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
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

// ---- has_extension ----

#[test]
fn has_extension_ignores_ascii_case() {
    assert!(has_extension("report.TXT", "txt"));
    assert!(has_extension("report.txt", "TXT"));
    assert!(has_extension("report.TxT", "tXt"));
}

#[test]
fn has_extension_uses_last_extension_only() {
    assert!(has_extension("archive.tar.gz", "gz"));
    assert!(!has_extension("archive.tar.gz", "tar"));
    assert!(!has_extension("archive.tar.gz", "tar.gz"));
}

#[test]
fn has_extension_without_extension_never_matches() {
    assert!(!has_extension("Makefile", "txt"));
    assert!(!has_extension("Makefile", ""));
    assert!(!has_extension(".bashrc", "bashrc"));
    assert!(!has_extension("notes.", ""));
    assert!(!has_extension("", ""));
    assert!(!has_extension("/", "txt"));
}

#[test]
fn has_extension_empty_ext_never_matches() {
    assert!(!has_extension("a.txt", ""));
}

#[test]
fn has_extension_does_not_accept_leading_dot() {
    assert!(!has_extension("a.txt", ".txt"));
}

#[test]
fn has_extension_only_looks_at_file_name() {
    assert!(!has_extension("/some.dir/file", "dir"));
    assert!(has_extension("/some.dir/file.rs", "rs"));
}

#[test]
fn has_extension_non_ascii_compared_exactly() {
    assert!(has_extension("photo.jpé", "jpé"));
    assert!(!has_extension("photo.JPÉ", "jpé"));
}

#[test]
fn has_extension_accepts_many_input_types() {
    let ext_string = String::from("txt");
    assert!(has_extension(Path::new("a.txt"), &ext_string));
    assert!(has_extension(PathBuf::from("a.txt"), ext_string.as_str()));
    assert!(has_extension(String::from("a.txt"), OsStr::new("txt")));
    assert!(has_extension(OsString::from("a.txt"), OsString::from("TXT")));
    let owned = PathBuf::from("a.txt");
    assert!(has_extension(&owned, ext_string));
}

// ---- count_lines ----

#[test]
fn count_lines_empty_file_is_zero() {
    let dir = TempDir::new();
    assert_eq!(count_lines(dir.file("e", b"")).unwrap(), 0);
}

#[test]
fn count_lines_counts_final_unterminated_line() {
    let dir = TempDir::new();
    assert_eq!(count_lines(dir.file("a", b"one")).unwrap(), 1);
    assert_eq!(count_lines(dir.file("b", b"one\ntwo")).unwrap(), 2);
}

#[test]
fn count_lines_trailing_newline_does_not_add_line() {
    let dir = TempDir::new();
    assert_eq!(count_lines(dir.file("a", b"one\n")).unwrap(), 1);
    assert_eq!(count_lines(dir.file("b", b"one\ntwo\n")).unwrap(), 2);
}

#[test]
fn count_lines_counts_blank_lines() {
    let dir = TempDir::new();
    assert_eq!(count_lines(dir.file("a", b"\n")).unwrap(), 1);
    assert_eq!(count_lines(dir.file("b", b"\n\n\n")).unwrap(), 3);
}

#[test]
fn count_lines_handles_crlf_and_non_utf8() {
    let dir = TempDir::new();
    assert_eq!(count_lines(dir.file("a", b"a\r\nb\r\n")).unwrap(), 2);
    assert_eq!(count_lines(dir.file("b", b"\xff\xfe\n\x80")).unwrap(), 2);
}

#[test]
fn count_lines_handles_files_larger_than_buffer() {
    let dir = TempDir::new();
    let contents = "x".repeat(99) + "\n";
    let big = contents.repeat(10_000) + "tail";
    assert_eq!(count_lines(dir.file("big", big.as_bytes())).unwrap(), 10_001);
}

#[test]
fn count_lines_missing_file_reports_error_with_path() {
    let dir = TempDir::new();
    let missing = dir.0.join("does-not-exist");
    let err = count_lines(&missing).unwrap_err();
    assert!(err.is_not_found());
    assert_eq!(err.path(), missing);
    assert!(err.to_string().contains("does-not-exist"));
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn count_lines_directory_is_an_error() {
    let dir = TempDir::new();
    let err = count_lines(&dir.0).unwrap_err();
    assert_eq!(err.path(), dir.0);
}

#[test]
fn count_lines_accepts_many_input_types() {
    let dir = TempDir::new();
    let path = dir.file("a", b"1\n2\n");
    assert_eq!(count_lines(&path).unwrap(), 2);
    assert_eq!(count_lines(path.as_path()).unwrap(), 2);
    assert_eq!(count_lines(path.to_str().unwrap()).unwrap(), 2);
    assert_eq!(count_lines(path.to_string_lossy().into_owned()).unwrap(), 2);
    assert_eq!(count_lines(path.into_os_string()).unwrap(), 2);
}

// ---- relative_to ----

fn rel(path: &str, base: &str) -> Option<PathBuf> {
    relative_to(path, base)
}

#[test]
fn relative_to_returns_remainder() {
    assert_eq!(rel("/srv/app/logs/a.log", "/srv/app"), Some("logs/a.log".into()));
    assert_eq!(rel("src/lib.rs", "src"), Some("lib.rs".into()));
}

#[test]
fn relative_to_self_is_empty() {
    assert_eq!(rel("/srv/app", "/srv/app"), Some(PathBuf::new()));
    assert_eq!(rel("/srv/app/", "/srv/app"), Some(PathBuf::new()));
    assert_eq!(rel("/srv/app", "/srv/app/"), Some(PathBuf::new()));
}

#[test]
fn relative_to_compares_whole_components() {
    assert_eq!(rel("/srv/application/x", "/srv/app"), None);
    assert_eq!(rel("/srv/ap", "/srv/app"), None);
}

#[test]
fn relative_to_ignores_redundant_separators_and_dot() {
    assert_eq!(rel("/srv//app/./logs", "/srv/app"), Some("logs".into()));
    assert_eq!(rel("/srv/app/logs", "/srv//app/"), Some("logs".into()));
}

#[test]
fn relative_to_outside_base_is_none() {
    assert_eq!(rel("/etc/passwd", "/srv/app"), None);
    assert_eq!(rel("/srv", "/srv/app"), None);
}

#[test]
fn relative_to_does_not_mix_absolute_and_relative() {
    assert_eq!(rel("srv/app/x", "/srv/app"), None);
    assert_eq!(rel("/srv/app/x", "srv/app"), None);
}

#[test]
fn relative_to_does_not_resolve_parent_components() {
    assert_eq!(rel("/srv/app/../other", "/srv/app"), Some("../other".into()));
    assert_eq!(rel("/srv/other", "/srv/app/.."), None);
}

#[test]
fn relative_to_root_and_empty_base() {
    assert_eq!(rel("/srv/app", "/"), Some("srv/app".into()));
    assert_eq!(rel("a/b", ""), Some("a/b".into()));
}

#[test]
fn relative_to_accepts_many_input_types() {
    let base = PathBuf::from("/srv/app");
    let expected = Some(PathBuf::from("logs"));
    assert_eq!(relative_to(Path::new("/srv/app/logs"), &base), expected);
    assert_eq!(relative_to(String::from("/srv/app/logs"), base.as_path()), expected);
    assert_eq!(relative_to(OsString::from("/srv/app/logs"), "/srv/app"), expected);
    assert_eq!(relative_to(PathBuf::from("/srv/app/logs"), base), expected);
}
