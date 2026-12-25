//! Filesystem path helpers.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`,
/// ignoring ASCII case.
///
/// `ext` is given without the leading dot. A path with no extension never
/// matches, and neither does a file name ending in a bare dot (such as
/// `notes.`), since its extension is empty.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(!has_extension("Makefile", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    match path.as_ref().extension() {
        Some(actual) if !actual.is_empty() => actual.eq_ignore_ascii_case(ext),
        _ => false,
    }
}

/// Returns the number of lines in the file at `path`.
///
/// A final line without a trailing newline still counts as a line, and an
/// empty file has zero lines. Lines are delimited by `\n`, so `\r\n` line
/// endings are counted correctly. The file does not need to be valid UTF-8.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read.
pub fn count_lines(path: impl AsRef<Path>) -> io::Result<usize> {
    let mut file = File::open(path)?;
    let mut buf = [0u8; 8192];
    let mut lines = 0;
    let mut last_byte = None;
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        lines += buf[..n].iter().filter(|&&b| b == b'\n').count();
        last_byte = Some(buf[n - 1]);
    }
    match last_byte {
        Some(b) if b != b'\n' => Ok(lines + 1),
        _ => Ok(lines),
    }
}

/// Returns the part of `path` that lies inside `base`, or `None` if `path`
/// is not inside `base`.
///
/// The comparison is done component by component without touching the
/// filesystem, so `/srv/application` is not inside `/srv/app`. Paths are not
/// canonicalized: `..` components and symlinks are not resolved. A path
/// relative to itself is the empty path.
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use pathkit::relative_to;
///
/// assert_eq!(
///     relative_to("/srv/app/logs/a.log", "/srv/app").as_deref(),
///     Some(Path::new("logs/a.log")),
/// );
/// assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
/// ```
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref().strip_prefix(base).ok().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary file that is removed when dropped.
    struct TempFile(PathBuf);

    impl TempFile {
        fn with_contents(contents: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "pathkit-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(name);
            fs::write(&path, contents).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn has_extension_matches_exactly() {
        assert!(has_extension("report.txt", "txt"));
        assert!(has_extension("/var/log/report.txt", "txt"));
    }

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
    fn has_extension_rejects_different_extension() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", ".txt"));
    }

    #[test]
    fn has_extension_without_extension_never_matches() {
        assert!(!has_extension("Makefile", "Makefile"));
        assert!(!has_extension("Makefile", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension(".bashrc", ""));
        assert!(!has_extension("notes.", ""));
        assert!(!has_extension("", ""));
        assert!(!has_extension("/", ""));
        assert!(!has_extension("dir.d/file", "d"));
    }

    #[test]
    fn has_extension_accepts_many_argument_types() {
        let ext = String::from("rs");
        assert!(has_extension(String::from("lib.rs"), &ext));
        assert!(has_extension(PathBuf::from("lib.rs"), ext.as_str()));
        assert!(has_extension(Path::new("lib.rs"), OsStr::new("rs")));
        let path = PathBuf::from("lib.rs");
        assert!(has_extension(&path, ext));
        assert!(has_extension(path, "RS"));
    }

    #[test]
    fn count_lines_empty_file_has_zero_lines() {
        let file = TempFile::with_contents(b"");
        assert_eq!(count_lines(&file.0).unwrap(), 0);
    }

    #[test]
    fn count_lines_counts_trailing_newline_lines() {
        let file = TempFile::with_contents(b"one\ntwo\nthree\n");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_counts_final_line_without_newline() {
        let file = TempFile::with_contents(b"one\ntwo\nthree");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
        let file = TempFile::with_contents(b"only");
        assert_eq!(count_lines(&file.0).unwrap(), 1);
    }

    #[test]
    fn count_lines_counts_blank_lines() {
        let file = TempFile::with_contents(b"\n");
        assert_eq!(count_lines(&file.0).unwrap(), 1);
        let file = TempFile::with_contents(b"\n\n\n");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_handles_crlf_and_non_utf8() {
        let file = TempFile::with_contents(b"a\r\nb\r\n");
        assert_eq!(count_lines(&file.0).unwrap(), 2);
        let file = TempFile::with_contents(b"\xff\xfe\n\x80");
        assert_eq!(count_lines(&file.0).unwrap(), 2);
    }

    #[test]
    fn count_lines_handles_files_larger_than_buffer() {
        let line = "x".repeat(999) + "\n";
        let contents = line.repeat(100) + "tail";
        let file = TempFile::with_contents(contents.as_bytes());
        assert_eq!(count_lines(&file.0).unwrap(), 101);
    }

    #[test]
    fn count_lines_reports_missing_file() {
        let file = TempFile::with_contents(b"");
        let path = file.0.clone();
        drop(file);
        let err = count_lines(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn count_lines_reports_directory_error() {
        assert!(count_lines(std::env::temp_dir()).is_err());
    }

    #[test]
    fn relative_to_returns_remainder() {
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log")),
        );
        assert_eq!(
            relative_to("src/lib.rs", "src"),
            Some(PathBuf::from("lib.rs")),
        );
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("/srv/app/", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("", ""), Some(PathBuf::new()));
    }

    #[test]
    fn relative_to_compares_whole_components() {
        assert_eq!(relative_to("/srv/application/a.log", "/srv/app"), None);
        assert_eq!(relative_to("/srv/ap", "/srv/app"), None);
    }

    #[test]
    fn relative_to_ignores_redundant_separators() {
        assert_eq!(
            relative_to("/srv//app/./logs/a.log", "/srv/app/"),
            Some(PathBuf::from("logs/a.log")),
        );
    }

    #[test]
    fn relative_to_returns_none_outside_base() {
        assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
        assert_eq!(relative_to("/srv", "/srv/app"), None);
        assert_eq!(relative_to("srv/app/a.log", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app/a.log", "srv/app"), None);
    }

    #[test]
    fn relative_to_root_base() {
        assert_eq!(relative_to("/srv/app", "/"), Some(PathBuf::from("srv/app")));
    }

    #[test]
    fn relative_to_accepts_many_argument_types() {
        let base = PathBuf::from("/srv/app");
        assert_eq!(
            relative_to(String::from("/srv/app/x"), &base),
            Some(PathBuf::from("x")),
        );
        assert_eq!(
            relative_to(Path::new("/srv/app/x"), base),
            Some(PathBuf::from("x")),
        );
    }
}
