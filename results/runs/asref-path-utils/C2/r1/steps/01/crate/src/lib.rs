//! Filesystem path helpers.
//!
//! All functions accept anything that converts into a [`Path`] (`&str`, `String`,
//! `PathBuf`, `&Path`, `OsString`, ...), so callers do not need to convert first.

use std::backtrace::Backtrace;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Component, Path, PathBuf};

/// Returns `true` if the file name of `path` has the extension `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot (`"txt"`, not `".txt"`). A path without an
/// extension never matches, and an empty `ext` never matches anything. Only the last
/// extension is considered, so `archive.tar.gz` has extension `gz`. Files such as
/// `.bashrc` have no extension. Non-UTF-8 paths are supported.
///
/// This does not touch the filesystem.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(has_extension("/var/log/app.log", "LOG"));
/// assert!(!has_extension("Makefile", "txt"));
/// assert!(!has_extension("archive.tar.gz", "tar"));
/// ```
#[must_use]
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    let ext = ext.as_ref();
    if ext.is_empty() {
        return false;
    }
    path.as_ref()
        .extension()
        .is_some_and(|actual| actual.eq_ignore_ascii_case(ext))
}

/// Error returned by [`count_lines`] when the file cannot be read.
///
/// Carries the path that failed and the underlying I/O error (available via
/// [`Error::source`] and [`CountLinesError::io_error`]).
pub struct CountLinesError {
    path: PathBuf,
    source: io::Error,
    backtrace: Backtrace,
}

impl CountLinesError {
    /// The path that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The underlying I/O error.
    #[must_use]
    pub fn io_error(&self) -> &io::Error {
        &self.source
    }

    /// The kind of the underlying I/O error, e.g. [`io::ErrorKind::NotFound`].
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.source.kind()
    }
}

impl fmt::Debug for CountLinesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CountLinesError")
            .field("path", &self.path)
            .field("source", &self.source)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for CountLinesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to count lines in `{}`", self.path.display())
    }
}

impl Error for CountLinesError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// Reads the file at `path` and returns its number of lines.
///
/// Lines are terminated by `\n` (so `\r\n` files count correctly too). A final line
/// without a trailing newline still counts, and an empty file has 0 lines. The file is
/// streamed, so large files are fine, and its contents need not be valid UTF-8.
///
/// # Errors
///
/// Returns [`CountLinesError`] if the file cannot be opened or read (for example it does
/// not exist, is a directory, or permission is denied).
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let path = std::env::temp_dir().join("pathkit_doc_count_lines.txt");
/// std::fs::write(&path, "one\ntwo\nthree")?;
/// assert_eq!(pathkit::count_lines(&path)?, 3);
/// # std::fs::remove_file(&path)?;
/// # Ok(())
/// # }
/// ```
pub fn count_lines(path: impl AsRef<Path>) -> Result<u64, CountLinesError> {
    let path = path.as_ref();
    count_lines_inner(path).map_err(|source| CountLinesError {
        path: path.to_path_buf(),
        source,
        backtrace: Backtrace::capture(),
    })
}

#[expect(
    clippy::naive_bytecount,
    reason = "avoid a dependency; the simple loop is fast enough"
)]
fn count_lines_inner(path: &Path) -> io::Result<u64> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut lines = 0u64;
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
        lines += buf.iter().filter(|&&b| b == b'\n').count() as u64;
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    if last_byte.is_some_and(|b| b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// Returns `path` relative to `base` if `path` is inside `base`, otherwise `None`.
///
/// The comparison is purely lexical, component by component; the filesystem is not
/// accessed. Redundant separators, trailing slashes and `.` components are ignored, so
/// `/srv//app/`, `/srv/./app` and `/srv/app` are all equivalent, as are `./logs` and
/// `logs`. `..` components are *not* resolved (doing so lexically is wrong in the
/// presence of symlinks), so canonicalize first if you need that. An absolute path is
/// never inside a relative base, or vice versa. Comparison is case-sensitive.
///
/// A path relative to itself is the empty path.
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
/// assert_eq!(relative_to("/srv/app", "/srv/app").as_deref(), Some(Path::new("")));
/// assert_eq!(relative_to("/srv/application", "/srv/app"), None);
/// ```
#[must_use]
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    fn significant(p: &Path) -> impl Iterator<Item = Component<'_>> {
        p.components().filter(|c| !matches!(c, Component::CurDir))
    }

    let mut path_components = significant(path.as_ref());
    for base_component in significant(base.as_ref()) {
        if path_components.next() != Some(base_component) {
            return None;
        }
    }
    Some(path_components.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::fs;

    // ---- has_extension ----

    #[test]
    fn extension_matches_ignoring_case() {
        assert!(has_extension("report.TXT", "txt"));
        assert!(has_extension("report.txt", "TXT"));
        assert!(has_extension("report.TxT", "tXt"));
        assert!(has_extension("/a/b/report.txt", "txt"));
    }

    #[test]
    fn extension_accepts_many_input_types() {
        let ext_from_config = String::from("Log");
        assert!(has_extension(PathBuf::from("x/app.log"), &ext_from_config));
        assert!(has_extension(
            Path::new("app.log"),
            ext_from_config.as_str()
        ));
        assert!(has_extension(
            String::from("app.log"),
            OsString::from("log")
        ));
        assert!(has_extension(OsStr::new("app.log"), "log"));
    }

    #[test]
    fn no_extension_never_matches() {
        assert!(!has_extension("Makefile", "txt"));
        assert!(!has_extension("Makefile", ""));
        assert!(!has_extension(".bashrc", "bashrc"));
        assert!(!has_extension("", ""));
        assert!(!has_extension("/", "txt"));
        assert!(!has_extension("dir.d/", "txt"));
    }

    #[test]
    fn trailing_dot_does_not_match_empty_ext() {
        assert!(!has_extension("file.", ""));
    }

    #[test]
    fn only_last_extension_counts() {
        assert!(has_extension("archive.tar.gz", "gz"));
        assert!(!has_extension("archive.tar.gz", "tar"));
        assert!(!has_extension("archive.tar.gz", "tar.gz"));
    }

    #[test]
    fn extension_with_dot_does_not_match() {
        assert!(!has_extension("report.txt", ".txt"));
    }

    #[test]
    fn extension_must_match_exactly() {
        assert!(!has_extension("report.txt", "tx"));
        assert!(!has_extension("report.txt", "txts"));
        assert!(!has_extension("dir.txt/report", "txt"));
    }

    #[test]
    fn non_ascii_extension_is_case_sensitive_beyond_ascii() {
        assert!(has_extension("file.ÄBC", "Äbc"));
        assert!(!has_extension("file.ÄBC", "äbc"));
    }

    #[cfg(unix)]
    #[test]
    fn extension_on_non_utf8_path() {
        use std::os::unix::ffi::OsStrExt;
        let name = OsStr::from_bytes(b"\xFFname.TXT");
        assert!(has_extension(name, "txt"));
    }

    // ---- count_lines ----

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, contents: &[u8]) -> Self {
            let path =
                std::env::temp_dir().join(format!("pathkit_test_{}_{name}", std::process::id()));
            fs::write(&path, contents).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn lines_of(name: &str, contents: &[u8]) -> u64 {
        let file = TempFile::new(name, contents);
        count_lines(&file.0).unwrap()
    }

    #[test]
    fn empty_file_has_zero_lines() {
        assert_eq!(lines_of("empty", b""), 0);
    }

    #[test]
    fn final_line_without_newline_counts() {
        assert_eq!(lines_of("no_trailing", b"a\nb\nc"), 3);
        assert_eq!(lines_of("single", b"a"), 1);
    }

    #[test]
    fn trailing_newline_does_not_add_line() {
        assert_eq!(lines_of("trailing", b"a\nb\nc\n"), 3);
        assert_eq!(lines_of("only_newline", b"\n"), 1);
        assert_eq!(lines_of("blank_lines", b"\n\n\n"), 3);
    }

    #[test]
    fn crlf_and_non_utf8() {
        assert_eq!(lines_of("crlf", b"a\r\nb\r\n"), 2);
        assert_eq!(lines_of("binary", b"\xFF\xFE\n\x00"), 2);
    }

    #[test]
    fn large_file_spanning_buffers() {
        let mut contents = b"line\n".repeat(100_000);
        contents.extend_from_slice(b"last");
        assert_eq!(lines_of("large", &contents), 100_001);
    }

    #[test]
    fn missing_file_is_reported() {
        let path = std::env::temp_dir().join("pathkit_test_definitely_missing.txt");
        let err = count_lines(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(err.path(), path);
        assert!(
            err.to_string()
                .contains("pathkit_test_definitely_missing.txt")
        );
        assert!(err.source().is_some());
    }

    #[test]
    fn directory_is_reported() {
        assert!(count_lines(std::env::temp_dir()).is_err());
    }

    #[test]
    fn count_lines_accepts_many_input_types() {
        let file = TempFile::new("types", b"x\ny\n");
        let as_string = file.0.to_str().unwrap().to_owned();
        assert_eq!(count_lines(&file.0).unwrap(), 2);
        assert_eq!(count_lines(file.0.as_path()).unwrap(), 2);
        assert_eq!(count_lines(&as_string).unwrap(), 2);
        assert_eq!(count_lines(as_string.as_str()).unwrap(), 2);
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
        assert_eq!(rel("a/b/c", "a"), Some("b/c".into()));
        assert_eq!(rel("/srv/app", "/"), Some("srv/app".into()));
    }

    #[test]
    fn relative_to_itself_is_empty() {
        assert_eq!(rel("/srv/app", "/srv/app"), Some(PathBuf::new()));
        assert_eq!(rel("a", "a"), Some(PathBuf::new()));
        assert_eq!(rel("/srv/app/", "/srv/app"), Some(PathBuf::new()));
    }

    #[test]
    fn relative_outside_base() {
        assert_eq!(rel("/srv/other/a.log", "/srv/app"), None);
        assert_eq!(rel("/srv", "/srv/app"), None);
        assert_eq!(rel("/etc/passwd", "/srv/app"), None);
    }

    #[test]
    fn relative_compares_whole_components() {
        assert_eq!(rel("/srv/application/x", "/srv/app"), None);
        assert_eq!(rel("/srv/ap", "/srv/app"), None);
    }

    #[test]
    fn relative_ignores_slashes_and_cur_dir() {
        assert_eq!(rel("/srv//app/logs/", "/srv/app/"), Some("logs".into()));
        assert_eq!(rel("/srv/./app/logs", "/srv/app"), Some("logs".into()));
        assert_eq!(rel("./logs/a.log", "logs"), Some("a.log".into()));
        assert_eq!(rel("logs/a.log", "./logs"), Some("a.log".into()));
        assert_eq!(rel("a", "."), Some("a".into()));
    }

    #[test]
    fn relative_absolute_vs_relative_never_match() {
        assert_eq!(rel("srv/app/x", "/srv/app"), None);
        assert_eq!(rel("/srv/app/x", "srv/app"), None);
    }

    #[test]
    fn relative_does_not_resolve_parent_dir() {
        assert_eq!(rel("/srv/app/../etc", "/srv/app"), Some("../etc".into()));
        assert_eq!(rel("/srv/other/../app/x", "/srv/app"), None);
    }

    #[test]
    fn relative_empty_base() {
        assert_eq!(rel("a/b", ""), Some("a/b".into()));
    }

    #[test]
    fn relative_accepts_many_input_types() {
        let base = PathBuf::from("/srv/app");
        let path = String::from("/srv/app/x");
        assert_eq!(relative_to(&path, &base), Some("x".into()));
        assert_eq!(
            relative_to(Path::new("/srv/app/x"), base.as_path()),
            Some("x".into())
        );
        assert_eq!(
            relative_to(OsString::from("/srv/app/x"), "/srv/app"),
            Some("x".into())
        );
    }
}
