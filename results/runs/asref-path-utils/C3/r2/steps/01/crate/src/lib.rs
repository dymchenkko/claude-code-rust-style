//! Filesystem path helpers.
//!
//! This crate offers small, focused helpers for working with paths:
//!
//! - [`has_extension`] checks a file extension, ignoring ASCII case.
//! - [`relative_to`] strips a base directory from a path, purely lexically.
//! - [`count_lines`] reads a file and counts its lines.
//!
//! All functions accept anything that can be viewed as a [`Path`] (`&str`,
//! `String`, `&Path`, `PathBuf`, `OsString`, ...). Only [`count_lines`]
//! touches the filesystem; the other helpers work on path components alone.
//!
//! # Examples
//!
//! ```
//! use std::path::Path;
//!
//! assert!(pathkit::has_extension("report.TXT", "txt"));
//! assert_eq!(
//!     pathkit::relative_to("/srv/app/logs/a.log", "/srv/app").as_deref(),
//!     Some(Path::new("logs/a.log")),
//! );
//! ```

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name's extension equals `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot, e.g. `"txt"`. The extension is the
/// part of the file name after the last dot, as defined by
/// [`Path::extension`]; so `archive.tar.gz` has extension `gz`, while dotfiles
/// such as `.bashrc` have no extension.
///
/// A path without an extension never matches, and neither does a file name
/// ending in a bare dot (`file.`). An empty `ext` therefore never matches.
///
/// Comparison is ASCII case-insensitive only; non-ASCII characters must match
/// exactly. Non-UTF-8 file names are supported.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(has_extension("/var/log/app.Log", "LOG"));
/// assert!(!has_extension("archive.tar.gz", "tar"));
/// assert!(!has_extension("README", "md"));
/// assert!(!has_extension(".bashrc", "bashrc"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool {
    let ext = ext.as_ref();
    match path.as_ref().extension() {
        Some(actual) => !actual.is_empty() && actual.eq_ignore_ascii_case(ext),
        None => false,
    }
}

/// Returns the part of `path` below `base`, or `None` if `path` is not inside `base`.
///
/// Paths are compared component by component without accessing the
/// filesystem: symlinks are not resolved, and `..` is not collapsed. Hence
/// `/srv/application` is *not* inside `/srv/app`, and an absolute path is
/// never inside a relative base (or vice versa). Redundant separators and
/// interior `.` components are ignored, as in [`Path::components`].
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
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref()
        .strip_prefix(base.as_ref())
        .ok()
        .map(Path::to_path_buf)
}

/// Reads the file at `path` and returns its number of lines.
///
/// Lines are terminated by `\n` (so `\r\n` endings count once). A final line
/// without a trailing newline still counts, and an empty file has 0 lines.
/// The file is read in chunks, so large files are not loaded into memory, and
/// its contents need not be valid UTF-8.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), pathkit::ReadError> {
/// # let path = std::env::temp_dir().join("pathkit-doc-count-lines.txt");
/// # std::fs::write(&path, "one\ntwo\nthree").unwrap();
/// let lines = pathkit::count_lines(&path)?;
/// assert_eq!(lines, 3);
/// # std::fs::remove_file(&path).unwrap();
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ReadError`] if the file cannot be opened or read, for example
/// because it does not exist, permission is denied, or `path` is a directory.
pub fn count_lines(path: impl AsRef<Path>) -> Result<u64, ReadError> {
    let path = path.as_ref();
    count_lines_inner(path).map_err(|source| ReadError::new(path, source))
}

fn count_lines_inner(path: &Path) -> io::Result<u64> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut newlines: u64 = 0;
    let mut last_byte = None;
    loop {
        let chunk = match reader.fill_buf() {
            Ok([]) => break,
            Ok(chunk) => chunk,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        #[expect(
            clippy::naive_bytecount,
            reason = "avoids a dependency; the compiler vectorizes this loop well"
        )]
        let in_chunk = chunk.iter().filter(|&&b| b == b'\n').count() as u64;
        newlines += in_chunk;
        last_byte = chunk.last().copied();
        let len = chunk.len();
        reader.consume(len);
    }
    // An unterminated final line still counts as a line.
    let unterminated = matches!(last_byte, Some(b) if b != b'\n');
    Ok(newlines + u64::from(unterminated))
}

/// Error returned when a file cannot be read.
///
/// Carries the path that failed and the underlying [`io::Error`], available
/// via [`std::error::Error::source`].
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    source: io::Error,
    backtrace: Backtrace,
}

impl ReadError {
    fn new(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            source,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the path of the file that could not be read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the kind of the underlying I/O error.
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.source.kind()
    }

    /// Returns `true` if the file does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        self.kind() == io::ErrorKind::NotFound
    }
}

impl Display for ReadError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "failed to read {}: {}", self.path.display(), self.source)?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
