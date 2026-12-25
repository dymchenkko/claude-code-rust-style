//! Filesystem path helpers.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns true if the file name of `path` has the extension `ext`,
/// ignoring ASCII case.
///
/// `ext` is given without the leading dot. A path with no extension never
/// matches, not even when `ext` is empty.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(!has_extension("README", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    path.as_ref()
        .extension()
        .is_some_and(|actual| actual.eq_ignore_ascii_case(ext.as_ref()))
}

/// Returns the number of lines in the file at `path`.
///
/// A final line without a trailing newline still counts as a line, and an
/// empty file has zero lines. The file is read as raw bytes, so it does not
/// need to be valid UTF-8.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read.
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
    if last_byte.is_some_and(|b| b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// Returns the part of `path` that lies inside `base`, or `None` if `path`
/// is not inside `base`.
///
/// Paths are compared component by component without touching the
/// filesystem, so symlinks and `..` components are not resolved. A path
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
/// assert_eq!(relative_to("/srv/application", "/srv/app"), None);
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

    /// A temporary file that is removed when dropped.
    struct TempFile(PathBuf);

    impl TempFile {
        fn with_contents(name: &str, contents: &[u8]) -> Self {
            let path =
                std::env::temp_dir().join(format!("pathkit-test-{}-{}", std::process::id(), name));
            fs::write(&path, contents).expect("failed to write temp file");
            TempFile(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn has_extension_matches_exact_case() {
        assert!(has_extension("report.txt", "txt"));
    }

    #[test]
    fn has_extension_ignores_ascii_case() {
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TXT"));
        assert!(has_extension("report.TxT", "tXt"));
    }

    #[test]
    fn has_extension_rejects_other_extensions() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", "txtx"));
    }

    #[test]
    fn has_extension_uses_only_last_extension() {
        assert!(has_extension("archive.tar.gz", "gz"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(!has_extension("archive.tar.gz", "tar.gz"));
    }

    #[test]
    fn has_extension_without_extension_never_matches() {
        assert!(!has_extension("README", "README"));
        assert!(!has_extension("README", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension(".bashrc", ""));
        assert!(!has_extension("", ""));
        assert!(!has_extension("/", ""));
    }

    #[test]
    fn has_extension_with_trailing_dot_matches_only_empty() {
        // `Path::extension` reports an empty extension for "file.".
        assert!(has_extension("file.", ""));
        assert!(!has_extension("file.", "txt"));
    }

    #[test]
    fn has_extension_ignores_directory_dots() {
        assert!(!has_extension("dir.txt/file", "txt"));
        assert!(has_extension("dir.d/file.txt", "txt"));
    }

    #[test]
    fn has_extension_accepts_many_argument_types() {
        let ext_from_config = String::from("Log");
        assert!(has_extension(Path::new("/var/a.log"), &ext_from_config));
        assert!(has_extension(PathBuf::from("/var/a.log"), ext_from_config));
        assert!(has_extension(String::from("a.log"), OsString::from("log")));
        assert!(has_extension(OsStr::new("a.log"), OsStr::new("LOG")));
    }

    #[cfg(unix)]
    #[test]
    fn has_extension_handles_non_utf8_names() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(OsStr::from_bytes(b"caf\xe9.TXT"));
        assert!(has_extension(path, "txt"));
    }

    #[test]
    fn count_lines_empty_file_is_zero() {
        let file = TempFile::with_contents("empty", b"");
        assert_eq!(count_lines(&file.0).unwrap(), 0);
    }

    #[test]
    fn count_lines_counts_terminated_lines() {
        let file = TempFile::with_contents("terminated", b"a\nb\nc\n");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_counts_unterminated_final_line() {
        let file = TempFile::with_contents("unterminated", b"a\nb\nc");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_single_line_without_newline() {
        let file = TempFile::with_contents("single", b"hello");
        assert_eq!(count_lines(&file.0).unwrap(), 1);
    }

    #[test]
    fn count_lines_counts_blank_lines() {
        let file = TempFile::with_contents("blank", b"\n\n\n");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_handles_crlf() {
        let file = TempFile::with_contents("crlf", b"a\r\nb\r\n");
        assert_eq!(count_lines(&file.0).unwrap(), 2);
    }

    #[test]
    fn count_lines_handles_non_utf8_contents() {
        let file = TempFile::with_contents("binary", b"\xff\xfe\n\x80");
        assert_eq!(count_lines(&file.0).unwrap(), 2);
    }

    #[test]
    fn count_lines_handles_files_larger_than_buffer() {
        let contents = "line\n".repeat(100_000);
        let file = TempFile::with_contents("large", contents.as_bytes());
        assert_eq!(count_lines(&file.0).unwrap(), 100_000);
    }

    #[test]
    fn count_lines_missing_file_is_error() {
        let path = std::env::temp_dir().join("pathkit-test-does-not-exist");
        let err = count_lines(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn count_lines_directory_is_error() {
        assert!(count_lines(std::env::temp_dir()).is_err());
    }

    #[test]
    fn relative_to_returns_remainder() {
        assert_eq!(
            relative_to("/srv/app/logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log"))
        );
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("src", "src"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_to_compares_whole_components() {
        assert_eq!(relative_to("/srv/application", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app.log", "/srv/app"), None);
    }

    #[test]
    fn relative_to_outside_base_is_none() {
        assert_eq!(relative_to("/etc/passwd", "/srv/app"), None);
        assert_eq!(relative_to("/srv", "/srv/app"), None);
    }

    #[test]
    fn relative_to_ignores_redundant_separators() {
        assert_eq!(
            relative_to("/srv//app/./logs/", "/srv/app/"),
            Some(PathBuf::from("logs"))
        );
    }

    #[test]
    fn relative_to_does_not_mix_absolute_and_relative() {
        assert_eq!(relative_to("srv/app/a", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app/a", "srv/app"), None);
    }

    #[test]
    fn relative_to_relative_paths() {
        assert_eq!(
            relative_to("src/bin/main.rs", "src"),
            Some(PathBuf::from("bin/main.rs"))
        );
    }

    #[test]
    fn relative_to_empty_base_contains_relative_paths() {
        assert_eq!(relative_to("a/b", ""), Some(PathBuf::from("a/b")));
    }

    #[test]
    fn relative_to_accepts_many_argument_types() {
        let base = PathBuf::from("/srv/app");
        let path = String::from("/srv/app/x");
        assert_eq!(relative_to(&path, &base), Some(PathBuf::from("x")));
        assert_eq!(
            relative_to(Path::new("/srv/app/x"), base.as_os_str()),
            Some(PathBuf::from("x"))
        );
    }
}
