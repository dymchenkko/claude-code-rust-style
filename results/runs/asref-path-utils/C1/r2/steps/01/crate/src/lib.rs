//! Filesystem path helpers.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`,
/// ignoring ASCII case.
///
/// `ext` is given without the leading dot. A path with no extension never
/// matches, and neither does an empty `ext` (so `"notes."` does not match
/// `""`). Non-UTF-8 file names are supported.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(!has_extension("README", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool {
    let ext = ext.as_ref();
    if ext.is_empty() {
        return false;
    }
    path.as_ref().extension().is_some_and(|actual| {
        actual
            .as_encoded_bytes()
            .eq_ignore_ascii_case(ext.as_bytes())
    })
}

/// Reads the file at `path` and returns its number of lines.
///
/// A final line without a trailing newline still counts; an empty file has
/// zero lines. Both `\n` and `\r\n` line endings are handled. The file is
/// streamed, so it need not be valid UTF-8 or fit in memory.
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

/// Returns the part of `path` below `base`, or `None` if `path` is not
/// inside `base`.
///
/// The comparison is done component by component without touching the
/// filesystem, so `/srv/application` is not inside `/srv/app`, and
/// redundant separators or `.` components are ignored. `..` components are
/// not resolved. A path relative to itself is the empty path.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use pathkit::relative_to;
///
/// assert_eq!(
///     relative_to("/srv/app/logs/a.log", "/srv/app").as_deref(),
///     Some(Path::new("logs/a.log")),
/// );
/// assert_eq!(relative_to("/srv/other", "/srv/app"), None);
/// ```
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref().strip_prefix(base).ok().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::ffi::OsStr;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary file that is deleted when dropped.
    struct TempFile(PathBuf);

    impl TempFile {
        fn with_contents(contents: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "pathkit-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::write(&path, contents).expect("failed to write temp file");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn has_extension_matches_ignoring_ascii_case() {
        assert!(has_extension("report.txt", "txt"));
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TxT"));
        assert!(has_extension("/var/log/archive.tar.GZ", "gz"));
    }

    #[test]
    fn has_extension_rejects_other_extensions() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", ".txt"));
    }

    #[test]
    fn has_extension_never_matches_without_extension() {
        assert!(!has_extension("README", "README"));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("notes.", ""));
        assert!(!has_extension("README", ""));
        assert!(!has_extension("", ""));
        assert!(!has_extension("dir.d/", "x"));
    }

    #[test]
    fn has_extension_accepts_many_argument_types() {
        let ext = String::from("rs");
        assert!(has_extension(Path::new("lib.rs"), &ext));
        assert!(has_extension(PathBuf::from("lib.rs"), ext.clone()));
        assert!(has_extension(String::from("lib.rs"), "RS"));
        assert!(has_extension(OsStr::new("lib.rs"), ext.as_str()));
    }

    #[cfg(unix)]
    #[test]
    fn has_extension_handles_non_utf8_file_names() {
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new(OsStr::from_bytes(b"caf\xe9.LOG"));
        assert!(has_extension(path, "log"));
        let bad_ext = Path::new(OsStr::from_bytes(b"file.\xe9"));
        assert!(!has_extension(bad_ext, "e"));
    }

    #[test]
    fn has_extension_does_not_fold_non_ascii_case() {
        assert!(has_extension("photo.ÄBC", "ÄBC"));
        assert!(!has_extension("photo.ÄBC", "äbc"));
    }

    #[test]
    fn count_lines_empty_file_is_zero() {
        let file = TempFile::with_contents(b"");
        assert_eq!(count_lines(&file.0).unwrap(), 0);
    }

    #[test]
    fn count_lines_counts_final_line_without_newline() {
        let file = TempFile::with_contents(b"one\ntwo\nthree");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_with_trailing_newline() {
        let file = TempFile::with_contents(b"one\ntwo\nthree\n");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_counts_blank_lines() {
        assert_eq!(count_lines(&TempFile::with_contents(b"\n").0).unwrap(), 1);
        assert_eq!(count_lines(&TempFile::with_contents(b"\n\n").0).unwrap(), 2);
        assert_eq!(count_lines(&TempFile::with_contents(b"x").0).unwrap(), 1);
    }

    #[test]
    fn count_lines_handles_crlf_and_non_utf8() {
        let file = TempFile::with_contents(b"a\r\n\xff\xfe\r\nc");
        assert_eq!(count_lines(&file.0).unwrap(), 3);
    }

    #[test]
    fn count_lines_handles_files_larger_than_buffer() {
        let contents = "line\n".repeat(100_000) + "last";
        let file = TempFile::with_contents(contents.as_bytes());
        assert_eq!(count_lines(&file.0).unwrap(), 100_001);
    }

    #[test]
    fn count_lines_reports_missing_file() {
        let path = std::env::temp_dir().join("pathkit-test-definitely-missing");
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
            Some(PathBuf::from("logs/a.log"))
        );
        assert_eq!(
            relative_to("src/bin/main.rs", "src"),
            Some(PathBuf::from("bin/main.rs"))
        );
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(relative_to("/srv/app/", "/srv/app"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_to_compares_whole_components() {
        assert_eq!(relative_to("/srv/application/x", "/srv/app"), None);
        assert_eq!(relative_to("/srv", "/srv/app"), None);
        assert_eq!(relative_to("/other/app", "/srv/app"), None);
    }

    #[test]
    fn relative_to_ignores_redundant_separators_and_dots() {
        assert_eq!(
            relative_to("/srv//app/./logs/a.log", "/srv/app/"),
            Some(PathBuf::from("logs/a.log"))
        );
    }

    #[test]
    fn relative_to_does_not_mix_absolute_and_relative() {
        assert_eq!(relative_to("srv/app/a", "/srv/app"), None);
        assert_eq!(relative_to("/srv/app/a", "srv/app"), None);
    }

    #[test]
    fn relative_to_accepts_many_argument_types() {
        let base = PathBuf::from("/srv/app");
        let path = String::from("/srv/app/a.log");
        assert_eq!(relative_to(&path, &base), Some(PathBuf::from("a.log")));
        assert_eq!(
            relative_to(Path::new(&path), base.as_os_str()),
            Some(PathBuf::from("a.log"))
        );
    }
}
