//! Filesystem path helpers.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`,
/// compared ignoring ASCII case.
///
/// `ext` is given without the leading dot (`"txt"`, not `".txt"`). A path with
/// no extension never matches, and an empty `ext` never matches either (so
/// `"file."` does not have extension `""`). Dotfiles such as `.bashrc` have no
/// extension. Non-UTF-8 paths are supported.
///
/// ```
/// assert!(pathkit::has_extension("report.TXT", "txt"));
/// assert!(!pathkit::has_extension("Makefile", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool {
    let ext = ext.as_ref();
    if ext.is_empty() {
        return false;
    }
    match path.as_ref().extension() {
        Some(actual) => actual
            .as_encoded_bytes()
            .eq_ignore_ascii_case(ext.as_bytes()),
        None => false,
    }
}

/// Reads the file at `path` and returns the number of lines it contains.
///
/// A final line without a trailing newline still counts; an empty file has 0
/// lines. Lines are delimited by `\n` (so `\r\n` files count correctly), and the
/// file need not be valid UTF-8. The file is streamed, not loaded into memory.
///
/// # Errors
///
/// Returns any I/O error from opening or reading the file (e.g. it does not
/// exist, is a directory, or permission is denied).
pub fn count_lines(path: impl AsRef<Path>) -> io::Result<usize> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut lines = 0;
    let mut last_byte = None;
    loop {
        let buf = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if buf.is_empty() {
            break;
        }
        lines += buf.iter().filter(|&&b| b == b'\n').count();
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    if matches!(last_byte, Some(b) if b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// If `path` is inside `base`, returns the remainder of `path` after `base`.
///
/// Comparison is purely lexical, component by component, with no filesystem
/// access: symlinks are not resolved and `..` is not collapsed. Redundant
/// separators and interior `.` components are ignored (`/srv//app/./x` is
/// inside `/srv/app`). A path relative to itself is the empty path. Returns
/// `None` if `path` is not inside `base`, including when one is absolute and the
/// other relative, or when `base` only shares a string prefix (`/srv/application`
/// is not inside `/srv/app`).
///
/// ```
/// use std::path::Path;
/// assert_eq!(
///     pathkit::relative_to("/srv/app/logs/a.log", "/srv/app").as_deref(),
///     Some(Path::new("logs/a.log")),
/// );
/// assert_eq!(pathkit::relative_to("/etc/passwd", "/srv/app"), None);
/// ```
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref()
        .strip_prefix(base.as_ref())
        .ok()
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::fs;

    // ---- has_extension ----

    #[test]
    fn extension_matches_ignoring_ascii_case() {
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TXT"));
        assert!(has_extension("report.TxT", "tXt"));
        assert!(has_extension("/var/log/a.log", "log"));
    }

    #[test]
    #[allow(clippy::needless_borrows_for_generic_args)] // borrowed forms are the point
    fn extension_accepts_many_path_and_ext_forms() {
        let ext_owned = String::from("txt");
        assert!(has_extension(Path::new("a.txt"), "txt"));
        assert!(has_extension(PathBuf::from("a.txt"), &ext_owned));
        assert!(has_extension(String::from("a.txt"), ext_owned.clone()));
        assert!(has_extension(OsStr::new("a.txt"), "txt"));
        assert!(has_extension(&PathBuf::from("dir/a.txt"), "txt"));
    }

    #[test]
    fn extension_mismatch() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", "txtx"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(has_extension("archive.tar.gz", "gz"));
    }

    #[test]
    fn no_extension_never_matches() {
        assert!(!has_extension("Makefile", "txt"));
        assert!(!has_extension("Makefile", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("file.", ""));
        assert!(!has_extension("", "txt"));
        assert!(!has_extension("dir.txt/", "")); // trailing slash: file name is dir.txt
        assert!(!has_extension("/", "txt"));
    }

    #[test]
    fn extension_is_from_file_name_not_directory() {
        assert!(!has_extension("dir.txt/file", "txt"));
    }

    #[test]
    fn extension_case_folding_is_ascii_only() {
        // Non-ASCII letters are compared exactly.
        assert!(has_extension("a.ÄBC", "ÄBC"));
        assert!(!has_extension("a.ÄBC", "äbc"));
    }

    #[cfg(unix)]
    #[test]
    fn extension_on_non_utf8_path() {
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(OsStr::from_bytes(b"\xff\xfe.TXT"));
        assert!(has_extension(p, "txt"));
        let p = Path::new(OsStr::from_bytes(b"name.\xff"));
        assert!(!has_extension(p, "txt"));
    }

    // ---- count_lines ----

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pathkit-test-{}-{}",
                std::process::id(),
                tag
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
        fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            fs::write(&p, contents).unwrap();
            p
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn count_lines_cases() {
        let t = TempDir::new("count");
        let cases: &[(&[u8], usize)] = &[
            (b"", 0),
            (b"\n", 1),
            (b"one", 1),
            (b"one\n", 1),
            (b"one\ntwo", 2),
            (b"one\ntwo\n", 2),
            (b"\n\n\n", 3),
            (b"a\r\nb\r\n", 2),
            (b"a\r\nb", 2),
            (b"\xff\xfe\nbinary", 2),
        ];
        for (i, (contents, expected)) in cases.iter().enumerate() {
            let p = t.file(&format!("f{i}"), contents);
            assert_eq!(count_lines(&p).unwrap(), *expected, "contents {contents:?}");
        }
    }

    #[test]
    fn count_lines_larger_than_buffer() {
        let t = TempDir::new("big");
        let mut contents = "x".repeat(20_000);
        contents.push('\n');
        let contents = contents.repeat(10) + "tail";
        let p = t.file("big", contents.as_bytes());
        assert_eq!(count_lines(&p).unwrap(), 11);
        assert_eq!(count_lines(p.as_path()).unwrap(), 11);
        assert_eq!(count_lines(p.to_str().unwrap()).unwrap(), 11);
    }

    #[test]
    fn count_lines_reports_errors() {
        let t = TempDir::new("err");
        let missing = t.0.join("does-not-exist");
        let err = count_lines(&missing).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        // A directory can't be read as a file.
        assert!(count_lines(&t.0).is_err());
    }

    // ---- relative_to ----

    fn rel(path: &str, base: &str) -> Option<PathBuf> {
        relative_to(path, base)
    }

    #[test]
    fn relative_inside() {
        assert_eq!(rel("/srv/app/logs/a.log", "/srv/app"), Some("logs/a.log".into()));
        assert_eq!(rel("/srv/app/logs/a.log", "/srv/app/"), Some("logs/a.log".into()));
        assert_eq!(rel("src/lib.rs", "src"), Some("lib.rs".into()));
        assert_eq!(rel("/srv/app/x", "/"), Some("srv/app/x".into()));
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(rel("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(rel("/srv/app/", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(rel("src", "src"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_compares_components_not_strings() {
        assert_eq!(rel("/srv/application/x", "/srv/app"), None);
        assert_eq!(rel("/srv//app/./logs", "/srv/app"), Some("logs".into()));
    }

    #[test]
    fn relative_outside() {
        assert_eq!(rel("/etc/passwd", "/srv/app"), None);
        assert_eq!(rel("/srv", "/srv/app"), None);
        assert_eq!(rel("srv/app/x", "/srv/app"), None);
        assert_eq!(rel("/srv/app/x", "srv/app"), None);
    }

    #[test]
    fn relative_is_lexical() {
        // `..` is not resolved; no filesystem access is made.
        assert_eq!(rel("/srv/app/../etc", "/srv/app"), Some("../etc".into()));
        assert_eq!(rel("/nonexistent/a/b", "/nonexistent"), Some("a/b".into()));
    }

    #[test]
    fn relative_accepts_many_forms() {
        let base = PathBuf::from("/srv/app");
        assert_eq!(
            relative_to(Path::new("/srv/app/a"), &base),
            Some(PathBuf::from("a"))
        );
        assert_eq!(
            relative_to(String::from("/srv/app/a"), base.as_path()),
            Some(PathBuf::from("a"))
        );
        assert_eq!(
            relative_to(PathBuf::from("/srv/app/a"), base),
            Some(PathBuf::from("a"))
        );
    }
}
