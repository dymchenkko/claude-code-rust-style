//! Filesystem path helpers.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`,
/// compared ignoring ASCII case.
///
/// `ext` is given without the leading dot (`"txt"`, not `".txt"`). A path
/// with no extension (including dotfiles such as `.bashrc` and names ending
/// in a bare dot such as `file.`) never matches.
///
/// ```
/// use pathkit::has_extension;
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(!has_extension("README", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    match path.as_ref().extension() {
        Some(actual) if !actual.is_empty() => actual.eq_ignore_ascii_case(ext.as_ref()),
        _ => false,
    }
}

/// Reads the file at `path` and returns its number of lines.
///
/// A final line without a trailing newline still counts; an empty file has
/// 0 lines. The file is read as raw bytes, so its contents need not be valid
/// UTF-8. Any error opening or reading the file is returned.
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

/// If `path` lies inside `base`, returns the remainder of `path` after `base`.
///
/// The comparison is purely lexical and component-wise: the filesystem is not
/// accessed, so symlinks and `..` are not resolved, and `/srv/application` is
/// *not* inside `/srv/app`. A path relative to itself is the empty path.
///
/// ```
/// use pathkit::relative_to;
/// use std::path::PathBuf;
/// assert_eq!(
///     relative_to("/srv/app/logs/a.log", "/srv/app"),
///     Some(PathBuf::from("logs/a.log")),
/// );
/// assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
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
    use std::ffi::OsString;
    use std::fs;

    // --- has_extension ---

    #[test]
    fn extension_matches_ignoring_case() {
        assert!(has_extension("report.txt", "txt"));
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TxT"));
        assert!(has_extension("/var/log/report.Txt", "txt"));
    }

    #[test]
    fn extension_mismatch() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", ".txt"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(has_extension("archive.tar.gz", "gz"));
    }

    #[test]
    fn no_extension_never_matches() {
        assert!(!has_extension("README", "README"));
        assert!(!has_extension("README", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("file.", ""));
        assert!(!has_extension("", ""));
        assert!(!has_extension("dir.d/", "x"));
        assert!(!has_extension("/", ""));
    }

    #[test]
    fn extension_only_looks_at_file_name() {
        assert!(!has_extension("some.txt/README", "txt"));
    }

    #[test]
    fn extension_accepts_many_argument_types() {
        let owned_path = PathBuf::from("a.LOG");
        let owned_ext = String::from("log");
        assert!(has_extension(&owned_path, &owned_ext));
        assert!(has_extension(owned_path.as_path(), owned_ext.as_str()));
        assert!(has_extension(String::from("a.log"), OsString::from("LOG")));
        assert!(has_extension(OsStr::new("a.log"), "log"));
        assert!(has_extension(owned_path, owned_ext));
    }

    // --- count_lines ---

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, contents: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "pathkit-test-{}-{}",
                std::process::id(),
                name
            ));
            fs::write(&path, contents).unwrap();
            TempFile(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn lines_of(name: &str, contents: &[u8]) -> usize {
        let f = TempFile::new(name, contents);
        count_lines(&f.0).unwrap()
    }

    #[test]
    fn count_lines_cases() {
        assert_eq!(lines_of("empty", b""), 0);
        assert_eq!(lines_of("one-nl", b"a\n"), 1);
        assert_eq!(lines_of("one-no-nl", b"a"), 1);
        assert_eq!(lines_of("two-no-nl", b"a\nb"), 2);
        assert_eq!(lines_of("two-nl", b"a\nb\n"), 2);
        assert_eq!(lines_of("blank-lines", b"\n\n\n"), 3);
        assert_eq!(lines_of("crlf", b"a\r\nb\r\n"), 2);
        assert_eq!(lines_of("non-utf8", b"\xff\xfe\n\x80"), 2);
    }

    #[test]
    fn count_lines_large_file_spanning_buffers() {
        let mut data = Vec::new();
        for i in 0..100_000 {
            data.extend_from_slice(format!("line {i}\n").as_bytes());
        }
        data.extend_from_slice(b"tail");
        assert_eq!(lines_of("large", &data), 100_001);
    }

    #[test]
    fn count_lines_reports_missing_file() {
        let err = count_lines("/definitely/does/not/exist.txt").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn count_lines_reports_directory() {
        assert!(count_lines(std::env::temp_dir()).is_err());
    }

    // --- relative_to ---

    #[test]
    fn relative_inside_base() {
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log"))
        );
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/srv/app/"),
            Some(PathBuf::from("logs/a.log"))
        );
        assert_eq!(
            relative_to("src/lib.rs", "src"),
            Some(PathBuf::from("lib.rs"))
        );
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/"),
            Some(PathBuf::from("srv/app/logs/a.log"))
        );
    }

    #[test]
    fn relative_to_itself_is_empty() {
        assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("/srv/app/", "/srv/app"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_is_component_wise() {
        assert_eq!(relative_to("/srv/application/x", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app", "/srv/app/logs"), None);
    }

    #[test]
    fn relative_outside_base() {
        assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
        assert_eq!(relative_to("srv/app/x", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app/x", "srv/app"), None);
    }

    #[test]
    fn relative_accepts_many_argument_types() {
        let base = PathBuf::from("/srv/app");
        let path = String::from("/srv/app/a");
        assert_eq!(relative_to(&path, &base), Some(PathBuf::from("a")));
        assert_eq!(relative_to(path.as_str(), base.as_path()), Some(PathBuf::from("a")));
        assert_eq!(relative_to(path, base), Some(PathBuf::from("a")));
    }
}
