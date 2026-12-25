//! Integration tests for the public path helpers.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use pathkit::{count_lines, has_extension, relative_to};

/// A uniquely named temp directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pathkit-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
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
fn extension_ignores_ascii_case() {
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
fn extension_uses_last_dot_only() {
    assert!(has_extension("archive.tar.gz", "gz"));
    assert!(!has_extension("archive.tar.gz", "tar"));
    assert!(!has_extension("archive.tar.gz", "tar.gz"));
}

#[test]
fn no_extension_never_matches() {
    assert!(!has_extension("README", "README"));
    assert!(!has_extension("README", ""));
    assert!(!has_extension(".bashrc", "bashrc"));
    assert!(!has_extension("file.", ""));
    assert!(!has_extension("", ""));
    assert!(!has_extension("/", ""));
}

#[test]
fn extension_is_taken_from_file_name_not_directories() {
    assert!(!has_extension("/data.d/README", "d"));
    assert!(has_extension("/data.d/notes.md", "md"));
}

#[test]
fn extension_does_not_strip_a_leading_dot() {
    assert!(!has_extension("report.txt", ".txt"));
}

#[test]
fn extension_case_folding_is_ascii_only() {
    assert!(has_extension("photo.ÉPS", "ÉPS"));
    assert!(!has_extension("photo.ÉPS", "éps"));
}

#[test]
fn extension_accepts_various_path_and_ext_types() {
    let ext_from_config = String::from("Log");
    assert!(has_extension(
        Path::new("/var/log/app.log"),
        &ext_from_config
    ));
    assert!(has_extension(
        PathBuf::from("app.LOG"),
        ext_from_config.clone()
    ));
    assert!(has_extension(OsString::from("app.log"), "log"));
    assert!(has_extension(String::from("app.log"), "log"));
}

#[cfg(unix)]
#[test]
fn extension_works_with_non_utf8_file_names() {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"caf\xE9.CSV");
    assert!(has_extension(name, "csv"));
}

// ---- relative_to ----

#[test]
fn relative_inside_base() {
    assert_eq!(
        relative_to("/srv/app/logs/a.log", "/srv/app"),
        Some(PathBuf::from("logs/a.log"))
    );
}

#[test]
fn relative_to_itself_is_empty() {
    let rel = relative_to("/srv/app", "/srv/app").unwrap();
    assert_eq!(rel, PathBuf::new());
    assert!(rel.as_os_str().is_empty());
}

#[test]
fn relative_compares_whole_components() {
    assert_eq!(relative_to("/srv/application/x", "/srv/app"), None);
    assert_eq!(relative_to("/srv/ap", "/srv/app"), None);
}

#[test]
fn relative_outside_base() {
    assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
    assert_eq!(relative_to("/srv", "/srv/app"), None);
}

#[test]
fn relative_absolute_and_relative_do_not_mix() {
    assert_eq!(relative_to("srv/app/x", "/srv/app"), None);
    assert_eq!(relative_to("/srv/app/x", "srv/app"), None);
}

#[test]
fn relative_with_relative_paths() {
    assert_eq!(
        relative_to("src/lib.rs", "src"),
        Some(PathBuf::from("lib.rs"))
    );
    assert_eq!(
        relative_to("src/lib.rs", ""),
        Some(PathBuf::from("src/lib.rs"))
    );
}

#[test]
fn relative_ignores_trailing_and_duplicate_separators() {
    assert_eq!(
        relative_to("/srv//app/logs/", "/srv/app/"),
        Some(PathBuf::from("logs"))
    );
}

#[test]
fn relative_does_not_resolve_parent_components() {
    assert_eq!(
        relative_to("/srv/app/../other", "/srv/app"),
        Some(PathBuf::from("../other"))
    );
    assert_eq!(relative_to("/srv/other", "/srv/app/.."), None);
}

#[test]
fn relative_accepts_various_types() {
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

// ---- count_lines ----

#[test]
fn count_lines_variants() {
    let dir = TempDir::new("count");
    let cases: &[(&[u8], u64)] = &[
        (b"", 0),
        (b"\n", 1),
        (b"one", 1),
        (b"one\n", 1),
        (b"one\ntwo", 2),
        (b"one\ntwo\n", 2),
        (b"\n\n\n", 3),
        (b"a\r\nb\r\n", 2),
        (b"a\r\nb", 2),
        (b"\xFF\xFE\nnot utf8 \x80", 2),
    ];
    for (i, (contents, expected)) in cases.iter().enumerate() {
        let path = dir.file(&format!("f{i}"), contents);
        assert_eq!(
            count_lines(&path).unwrap(),
            *expected,
            "contents: {contents:?}"
        );
    }
}

#[test]
fn count_lines_spanning_many_buffer_chunks() {
    let dir = TempDir::new("large");
    let line = "x".repeat(1000);
    let mut contents = String::new();
    for _ in 0..5000 {
        contents.push_str(&line);
        contents.push('\n');
    }
    contents.push_str("tail");
    let path = dir.file("big.txt", contents.as_bytes());
    assert_eq!(count_lines(path).unwrap(), 5001);
}

#[test]
fn count_lines_missing_file_reports_error() {
    let dir = TempDir::new("missing");
    let path = dir.0.join("does-not-exist.txt");
    let err = count_lines(&path).unwrap_err();
    assert!(err.is_not_found());
    assert_eq!(err.path(), path);
    assert!(err.to_string().contains("does-not-exist.txt"));
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn count_lines_on_directory_reports_error() {
    let dir = TempDir::new("dir");
    let err = count_lines(&dir.0).unwrap_err();
    assert!(!err.is_not_found());
}
