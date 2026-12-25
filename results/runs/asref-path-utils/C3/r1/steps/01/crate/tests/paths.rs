//! Integration tests for the public path helpers.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use pathkit::{count_lines, has_extension, relative_to};

/// A uniquely named scratch directory, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pathkit-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ---- has_extension ----

#[test]
fn extension_matches_ignoring_case() {
    assert!(has_extension("report.TXT", "txt"));
    assert!(has_extension("report.txt", "TXT"));
    assert!(has_extension("report.TxT", "tXt"));
}

#[test]
fn extension_mismatch() {
    assert!(!has_extension("report.txt", "md"));
    assert!(!has_extension("report.txt", "tx"));
    assert!(!has_extension("report.txt", "txtx"));
}

#[test]
fn extension_is_only_last_component() {
    assert!(has_extension("archive.tar.gz", "gz"));
    assert!(!has_extension("archive.tar.gz", "tar"));
    assert!(!has_extension("archive.tar.gz", "tar.gz"));
    // A dot in a directory name is not the file's extension.
    assert!(!has_extension("dir.txt/readme", "txt"));
}

#[test]
fn no_extension_never_matches() {
    assert!(!has_extension("Makefile", "Makefile"));
    assert!(!has_extension("Makefile", ""));
    assert!(!has_extension(".bashrc", "bashrc"));
    assert!(!has_extension("notes.", ""));
    assert!(!has_extension("", ""));
    assert!(!has_extension("/", ""));
}

#[test]
fn extension_accepts_many_path_forms() {
    let ext = String::from("log");
    assert!(has_extension(Path::new("/var/log/a.log"), &ext));
    assert!(has_extension(PathBuf::from("a.LOG"), ext.as_str()));
    assert!(has_extension(String::from("dir/a.log"), ext));
    assert!(has_extension(std::ffi::OsString::from("a.log"), "log"));
}

#[cfg(unix)]
#[test]
fn extension_with_non_utf8_file_name() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let path = Path::new(OsStr::from_bytes(b"caf\xE9.CSV"));
    assert!(has_extension(path, "csv"));
    let path = Path::new(OsStr::from_bytes(b"data.\xE9"));
    assert!(!has_extension(path, "e"));
}

// ---- count_lines ----

#[test]
fn count_lines_cases() {
    let dir = Scratch::new("count");
    let cases: &[(&[u8], usize)] = &[
        (b"", 0),
        (b"\n", 1),
        (b"one", 1),
        (b"one\n", 1),
        (b"one\ntwo", 2),
        (b"one\ntwo\n", 2),
        (b"\n\n\n", 3),
        (b"a\r\nb\r\n", 2),
        (b"\xFF\xFE\nnot utf8", 2),
    ];
    for (i, &(content, expected)) in cases.iter().enumerate() {
        let path = dir.file(&format!("case{i}.txt"), content);
        assert_eq!(count_lines(&path).unwrap(), expected, "content {content:?}");
    }
}

#[test]
fn count_lines_large_file_spanning_buffers() {
    let dir = Scratch::new("large");
    // Well beyond BufReader's default capacity, with no trailing newline.
    let mut content = format!("{}\n", "x".repeat(100)).repeat(10_000);
    content.push_str("tail");
    let path = dir.file("large.txt", content.as_bytes());
    assert_eq!(count_lines(path).unwrap(), 10_001);
}

#[test]
fn count_lines_missing_file_is_error() {
    let dir = Scratch::new("missing");
    let err = count_lines(dir.0.join("nope.txt")).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

#[test]
fn count_lines_directory_is_error() {
    let dir = Scratch::new("dir");
    assert!(count_lines(&dir.0).is_err());
}

// ---- relative_to ----

fn rel(path: &str, base: &str) -> Option<PathBuf> {
    relative_to(path, base)
}

#[test]
fn relative_inside_base() {
    assert_eq!(
        rel("/srv/app/logs/a.log", "/srv/app"),
        Some("logs/a.log".into())
    );
    assert_eq!(rel("src/lib.rs", "src"), Some("lib.rs".into()));
    assert_eq!(rel("/srv/app/x", "/"), Some("srv/app/x".into()));
}

#[test]
fn relative_to_itself_is_empty() {
    assert_eq!(rel("/srv/app", "/srv/app"), Some(PathBuf::new()));
    assert_eq!(rel("/srv/app/", "/srv/app"), Some(PathBuf::new()));
}

#[test]
fn relative_compares_whole_components() {
    assert_eq!(rel("/srv/application/a", "/srv/app"), None);
    assert_eq!(rel("/srv/ap", "/srv/app"), None);
}

#[test]
fn relative_outside_base() {
    assert_eq!(rel("/etc/hosts", "/srv/app"), None);
    assert_eq!(rel("/srv", "/srv/app"), None);
    // Absolute vs relative never match.
    assert_eq!(rel("srv/app/a", "/srv/app"), None);
    assert_eq!(rel("/srv/app/a", "srv/app"), None);
}

#[test]
fn relative_ignores_redundant_separators() {
    assert_eq!(
        rel("/srv//app/./logs/a.log", "/srv/app/"),
        Some("logs/a.log".into())
    );
}

#[test]
fn relative_does_not_resolve_parent_dirs() {
    assert_eq!(
        rel("/srv/app/../etc/passwd", "/srv/app"),
        Some("../etc/passwd".into())
    );
    assert_eq!(rel("/srv/other", "/srv/app/.."), None);
}

#[test]
fn relative_accepts_mixed_path_forms() {
    let base = PathBuf::from("/srv/app");
    assert_eq!(
        relative_to(String::from("/srv/app/a"), &base),
        Some(PathBuf::from("a"))
    );
    assert_eq!(
        relative_to(Path::new("/srv/app/a"), base.as_path()),
        Some(PathBuf::from("a"))
    );
}
