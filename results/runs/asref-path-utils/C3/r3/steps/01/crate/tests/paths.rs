//! Integration tests for the public path helpers.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use pathkit::{count_lines, has_extension, relative_to};

// ---- has_extension ----

#[test]
fn extension_matches_ignoring_case() {
    assert!(has_extension("report.TXT", "txt"));
    assert!(has_extension("report.txt", "TXT"));
    assert!(has_extension("report.TxT", "tXt"));
}

#[test]
fn extension_uses_last_component_only() {
    assert!(has_extension("/srv/app.d/notes.md", "md"));
    assert!(!has_extension("/srv/app.d/notes", "d"));
}

#[test]
fn extension_is_after_last_dot() {
    assert!(has_extension("archive.tar.gz", "gz"));
    assert!(!has_extension("archive.tar.gz", "tar"));
    assert!(!has_extension("archive.tar.gz", "tar.gz"));
}

#[test]
fn no_extension_never_matches() {
    for path in ["Makefile", ".bashrc", "trailing.", "", "/", "dir/"] {
        assert!(!has_extension(path, ""), "{path:?} with empty ext");
        assert!(!has_extension(path, "bashrc"), "{path:?}");
    }
}

#[test]
fn extension_with_dot_is_not_stripped() {
    assert!(!has_extension("report.txt", ".txt"));
}

#[test]
fn extension_accepts_many_input_types() {
    let ext_owned = String::from("rs");
    assert!(has_extension(Path::new("lib.rs"), &ext_owned));
    assert!(has_extension(PathBuf::from("lib.RS"), ext_owned));
    assert!(has_extension(OsString::from("lib.rs"), "rs"));
    assert!(has_extension(
        String::from("lib.rs"),
        Box::<str>::from("rs")
    ));
}

#[cfg(unix)]
#[test]
fn extension_works_for_non_utf8_paths() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let path = Path::new(OsStr::from_bytes(b"caf\xE9.LOG"));
    assert!(has_extension(path, "log"));
}

// ---- count_lines ----

fn write_temp(name: &str, contents: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pathkit-tests-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    path
}

#[test]
fn empty_file_has_zero_lines() {
    assert_eq!(count_lines(write_temp("empty", b"")).unwrap(), 0);
}

#[test]
fn trailing_newline_does_not_add_a_line() {
    assert_eq!(count_lines(write_temp("terminated", b"a\nb\n")).unwrap(), 2);
}

#[test]
fn unterminated_last_line_counts() {
    assert_eq!(count_lines(write_temp("unterminated", b"a\nb")).unwrap(), 2);
    assert_eq!(count_lines(write_temp("single", b"only")).unwrap(), 1);
}

#[test]
fn blank_lines_count() {
    assert_eq!(count_lines(write_temp("blank", b"\n\n\n")).unwrap(), 3);
}

#[test]
fn crlf_lines_count_once() {
    assert_eq!(count_lines(write_temp("crlf", b"a\r\nb\r\nc")).unwrap(), 3);
}

#[test]
fn non_utf8_contents_are_counted() {
    assert_eq!(
        count_lines(write_temp("binary", b"\xff\xfe\n\x00")).unwrap(),
        2
    );
}

#[test]
fn large_file_spanning_many_chunks() {
    let mut contents = "line\n".repeat(10_000);
    contents.push_str("tail");
    assert_eq!(
        count_lines(write_temp("large", contents.as_bytes())).unwrap(),
        10_001
    );
}

#[test]
fn missing_file_is_an_error() {
    let err = count_lines("/definitely/not/here.txt").unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn directory_is_an_error() {
    assert!(count_lines(std::env::temp_dir()).is_err());
}

// ---- relative_to ----

#[test]
fn relative_returns_remainder() {
    assert_eq!(
        relative_to("/srv/app/logs/a.log", "/srv/app"),
        Some(PathBuf::from("logs/a.log"))
    );
    assert_eq!(relative_to("a/b/c", "a"), Some(PathBuf::from("b/c")));
}

#[test]
fn relative_to_self_is_empty() {
    assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
    assert_eq!(relative_to("a/b", "a/b"), Some(PathBuf::new()));
}

#[test]
fn relative_compares_whole_components() {
    assert_eq!(relative_to("/srv/application/x", "/srv/app"), None);
    assert_eq!(relative_to("/srv/app", "/srv/app/logs"), None);
}

#[test]
fn relative_ignores_redundant_separators() {
    assert_eq!(
        relative_to("/srv//app/./logs/", "/srv/app/"),
        Some(PathBuf::from("logs"))
    );
}

#[test]
fn relative_does_not_mix_absolute_and_relative() {
    assert_eq!(relative_to("/srv/app/x", "srv/app"), None);
    assert_eq!(relative_to("srv/app/x", "/srv/app"), None);
}

#[test]
fn relative_does_not_resolve_parent_dirs() {
    assert_eq!(relative_to("/srv/other/../app/x", "/srv/app"), None);
}

#[test]
fn relative_accepts_many_input_types() {
    let base = PathBuf::from("/srv");
    assert_eq!(
        relative_to(String::from("/srv/x"), &base),
        Some(PathBuf::from("x"))
    );
    assert_eq!(
        relative_to(OsString::from("/srv/x"), base.as_path()),
        Some(PathBuf::from("x"))
    );
}
