//! Filesystem path helpers.
//!
//! Small, dependency-free utilities shared by several tools:
//!
//! - [`has_extension`] checks a file extension, ignoring ASCII case.
//! - [`count_lines`] counts the lines in a file.
//! - [`relative_to`] strips a base directory from a path, lexically.
//!
//! All functions accept paths in any form implementing [`AsRef<Path>`]
//! (`&str`, `String`, `&Path`, `PathBuf`, `OsString`, ...).
//!
//! ```
//! use pathkit::{has_extension, relative_to};
//! use std::path::Path;
//!
//! assert!(has_extension("report.TXT", "txt"));
//! assert_eq!(
//!     relative_to("/srv/app/logs/a.log", "/srv/app").as_deref(),
//!     Some(Path::new("logs/a.log")),
//! );
//! ```

use std::backtrace::Backtrace;
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot, e.g. `"txt"`. The extension is
/// whatever follows the last `.` in the file name, as defined by
/// [`Path::extension`]; so `archive.tar.gz` has the extension `gz`, while
/// `.bashrc` has no extension.
///
/// A path with no extension never matches, and an empty `ext` never matches
/// (not even a file name ending in a bare dot, such as `file.`).
///
/// Comparison is byte-wise with ASCII case folding only; non-ASCII characters
/// must match exactly.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(has_extension("/var/log/app.Log", String::from("LOG")));
/// assert!(!has_extension("README", "md"));
/// assert!(!has_extension("archive.tar.gz", "tar"));
/// ```
#[must_use]
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    let ext = ext.as_ref().as_encoded_bytes();
    if ext.is_empty() {
        return false;
    }
    path.as_ref()
        .extension()
        .is_some_and(|actual| actual.as_encoded_bytes().eq_ignore_ascii_case(ext))
}

/// Counts the lines in the file at `path`.
///
/// Lines are terminated by `\n` (so `\r\n` also works). A final line without a
/// trailing newline still counts, and an empty file has 0 lines. The file is
/// read in a streaming fashion and need not be valid UTF-8.
///
/// # Errors
///
/// Returns a [`CountLinesError`] if the file cannot be opened or read, for
/// example because it does not exist, is a directory, or permission is denied.
/// The error carries the offending path and the underlying [`io::Error`].
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let dir = tempfile::tempdir()?;
/// # let path = dir.path().join("notes.txt");
/// std::fs::write(&path, "first\nsecond\nthird")?;
/// assert_eq!(pathkit::count_lines(&path)?, 3);
/// # Ok(())
/// # }
/// ```
pub fn count_lines(path: impl AsRef<Path>) -> Result<u64, CountLinesError> {
    let path = path.as_ref();
    count_lines_inner(path).map_err(|source| CountLinesError::new(path, source))
}

fn count_lines_inner(path: &Path) -> io::Result<u64> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut newlines: u64 = 0;
    let mut last_byte = None;
    loop {
        let buf = match reader.fill_buf() {
            Ok([]) => break,
            Ok(buf) => buf,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        #[expect(
            clippy::naive_bytecount,
            reason = "avoid a dependency; the compiler vectorizes this loop well"
        )]
        let n = buf.iter().filter(|&&b| b == b'\n').count();
        newlines += n as u64;
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    let unterminated = last_byte.is_some_and(|b| b != b'\n');
    Ok(newlines + u64::from(unterminated))
}

/// Error returned by [`count_lines`] when the file cannot be read.
pub struct CountLinesError {
    path: PathBuf,
    source: io::Error,
    backtrace: Backtrace,
}

impl CountLinesError {
    fn new(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            source,
            backtrace: Backtrace::capture(),
        }
    }

    /// The path that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The kind of the underlying I/O error, e.g. [`io::ErrorKind::NotFound`].
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.source.kind()
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated if backtraces are enabled (e.g. via `RUST_BACKTRACE=1`).
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for CountLinesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CountLinesError")
            .field("path", &self.path)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for CountLinesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "failed to count lines in {}: {}",
            self.path.display(),
            self.source
        )
    }
}

impl std::error::Error for CountLinesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Returns the part of `path` below `base`, or `None` if `path` is not inside `base`.
///
/// The comparison is purely lexical, component by component, with no
/// filesystem access: symlinks are not resolved and `..` is not collapsed.
/// Redundant separators and interior `.` components are ignored, so
/// `/srv//app/./logs` is inside `/srv/app`. Partial component matches do not
/// count: `/srv/application` is *not* inside `/srv/app`.
///
/// Both paths should be in the same form (both absolute or both relative);
/// an absolute path is never inside a relative base and vice versa.
///
/// A path relative to itself is the empty path.
///
/// # Examples
///
/// ```
/// use pathkit::relative_to;
/// use std::path::{Path, PathBuf};
///
/// assert_eq!(
///     relative_to("/srv/app/logs/a.log", "/srv/app"),
///     Some(PathBuf::from("logs/a.log")),
/// );
/// assert_eq!(relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
/// assert_eq!(relative_to("/srv/application", "/srv/app"), None);
/// assert_eq!(relative_to(Path::new("/etc/passwd"), "/srv/app"), None);
/// ```
#[must_use]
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
    fn has_extension_matches_exact() {
        assert!(has_extension("report.txt", "txt"));
    }

    #[test]
    fn has_extension_ignores_ascii_case() {
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TXT"));
        assert!(has_extension("report.TxT", "tXt"));
    }

    #[test]
    fn has_extension_rejects_different_extension() {
        assert!(!has_extension("report.txt", "md"));
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", "txtx"));
    }

    #[test]
    fn has_extension_uses_last_extension_only() {
        assert!(has_extension("archive.tar.gz", "gz"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(!has_extension("archive.tar.gz", "tar.gz"));
    }

    #[test]
    fn has_extension_no_extension_never_matches() {
        assert!(!has_extension("README", "README"));
        assert!(!has_extension("README", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("", ""));
        assert!(!has_extension("/", ""));
    }

    #[test]
    fn has_extension_trailing_dot_never_matches() {
        assert!(!has_extension("file.", ""));
        assert!(!has_extension("file.", "file"));
    }

    #[test]
    fn has_extension_ignores_directory_dots() {
        assert!(!has_extension("/etc/conf.d/app", "d"));
        assert!(has_extension("/etc/conf.d/app.conf", "conf"));
    }

    #[test]
    fn has_extension_dot_in_ext_does_not_match() {
        // `ext` is documented as given without the dot.
        assert!(!has_extension("report.txt", ".txt"));
    }

    #[test]
    fn has_extension_non_ascii_is_case_sensitive() {
        assert!(has_extension("café.ÉTÉ", "été".to_uppercase()));
        assert!(!has_extension("café.été", "ÉTÉ"));
    }

    #[test]
    fn has_extension_accepts_many_input_types() {
        let ext_string = String::from("rs");
        assert!(has_extension(Path::new("lib.rs"), "rs"));
        assert!(has_extension(PathBuf::from("lib.rs"), &ext_string));
        assert!(has_extension(String::from("lib.rs"), ext_string.as_str()));
        assert!(has_extension(
            OsString::from("lib.rs"),
            OsString::from("RS")
        ));
        let owned = PathBuf::from("lib.rs");
        assert!(has_extension(&owned, OsStr::new("rs")));
    }

    // --- count_lines ---

    fn count(contents: &[u8]) -> u64 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        fs::write(&path, contents).unwrap();
        count_lines(&path).unwrap()
    }

    #[test]
    fn count_lines_empty_file() {
        assert_eq!(count(b""), 0);
    }

    #[test]
    fn count_lines_single_line_with_and_without_newline() {
        assert_eq!(count(b"hello"), 1);
        assert_eq!(count(b"hello\n"), 1);
    }

    #[test]
    fn count_lines_multiple_lines() {
        assert_eq!(count(b"a\nb\nc"), 3);
        assert_eq!(count(b"a\nb\nc\n"), 3);
    }

    #[test]
    fn count_lines_blank_lines_count() {
        assert_eq!(count(b"\n"), 1);
        assert_eq!(count(b"\n\n\n"), 3);
        assert_eq!(count(b"a\n\nb"), 3);
    }

    #[test]
    fn count_lines_crlf() {
        assert_eq!(count(b"a\r\nb\r\n"), 2);
        assert_eq!(count(b"a\r\nb"), 2);
    }

    #[test]
    fn count_lines_non_utf8() {
        assert_eq!(count(b"\xff\xfe\n\x80"), 2);
    }

    #[test]
    fn count_lines_larger_than_buffer() {
        // Exceeds BufReader's default 8 KiB capacity, exercising multiple chunks.
        let mut data = "x".repeat(99).into_bytes();
        data.push(b'\n');
        let data = data.repeat(1000);
        assert_eq!(count(&data), 1000);
        assert_eq!(count(&data[..data.len() - 1]), 1000);
    }

    #[test]
    fn count_lines_accepts_many_input_types() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.txt");
        fs::write(&path, "a\nb\n").unwrap();
        assert_eq!(count_lines(&path).unwrap(), 2);
        assert_eq!(count_lines(path.as_path()).unwrap(), 2);
        assert_eq!(count_lines(path.to_str().unwrap()).unwrap(), 2);
        assert_eq!(count_lines(path.to_string_lossy().into_owned()).unwrap(), 2);
        assert_eq!(count_lines(path.clone().into_os_string()).unwrap(), 2);
        assert_eq!(count_lines(path).unwrap(), 2);
    }

    #[test]
    fn count_lines_missing_file_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("does-not-exist");
        let err = count_lines(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(err.path(), path);
        assert!(err.to_string().contains("does-not-exist"));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn count_lines_directory_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(count_lines(dir.path()).is_err());
    }

    // --- relative_to ---

    fn rel(path: &str, base: &str) -> Option<PathBuf> {
        relative_to(path, base)
    }

    #[test]
    fn relative_to_spec_example() {
        assert_eq!(
            rel("/srv/app/logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log"))
        );
    }

    #[test]
    fn relative_to_self_is_empty() {
        assert_eq!(rel("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(rel("a/b", "a/b"), Some(PathBuf::new()));
        assert_eq!(rel("/", "/"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_to_trailing_separators_are_ignored() {
        assert_eq!(rel("/srv/app/", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(
            rel("/srv/app/logs", "/srv/app/"),
            Some(PathBuf::from("logs"))
        );
    }

    #[test]
    fn relative_to_redundant_separators_and_cur_dir() {
        assert_eq!(
            rel("/srv//app/./logs/a.log", "/srv/app"),
            Some(PathBuf::from("logs/a.log"))
        );
    }

    #[test]
    fn relative_to_partial_component_does_not_match() {
        assert_eq!(rel("/srv/application/x", "/srv/app"), None);
        assert_eq!(rel("/srv/ap", "/srv/app"), None);
    }

    #[test]
    fn relative_to_outside_base() {
        assert_eq!(rel("/etc/passwd", "/srv/app"), None);
        assert_eq!(rel("/srv", "/srv/app"), None);
    }

    #[test]
    fn relative_to_root_base() {
        assert_eq!(rel("/srv/app", "/"), Some(PathBuf::from("srv/app")));
    }

    #[test]
    fn relative_to_relative_paths() {
        assert_eq!(rel("src/lib.rs", "src"), Some(PathBuf::from("lib.rs")));
        assert_eq!(rel("src/lib.rs", ""), Some(PathBuf::from("src/lib.rs")));
    }

    #[test]
    fn relative_to_mixed_absolute_and_relative() {
        assert_eq!(rel("/srv/app/x", "srv/app"), None);
        assert_eq!(rel("srv/app/x", "/srv/app"), None);
    }

    #[test]
    fn relative_to_parent_dir_is_not_collapsed() {
        // Lexical only: `..` is a normal component, not resolved.
        assert_eq!(
            rel("/srv/app/../etc", "/srv/app"),
            Some(PathBuf::from("../etc"))
        );
        assert_eq!(rel("/srv/other/../app/x", "/srv/app"), None);
    }

    #[test]
    fn relative_to_does_not_touch_filesystem() {
        assert_eq!(
            rel("/definitely/not/here/file", "/definitely/not"),
            Some(PathBuf::from("here/file"))
        );
    }

    #[test]
    fn relative_to_accepts_many_input_types() {
        let expected = Some(PathBuf::from("b"));
        assert_eq!(relative_to(Path::new("a/b"), Path::new("a")), expected);
        assert_eq!(
            relative_to(PathBuf::from("a/b"), String::from("a")),
            expected
        );
        assert_eq!(
            relative_to(OsString::from("a/b"), OsStr::new("a")),
            expected
        );
        let (path, base) = (PathBuf::from("a/b"), PathBuf::from("a"));
        assert_eq!(relative_to(&path, &base), expected);
    }
}
