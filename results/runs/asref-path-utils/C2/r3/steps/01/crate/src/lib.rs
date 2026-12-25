//! Filesystem path helpers.
//!
//! Small, dependency-free utilities shared by several tools:
//!
//! - [`has_extension`] checks a file extension case-insensitively.
//! - [`count_lines`] counts the lines in a file.
//! - [`relative_to`] strips a base directory from a path, purely lexically.
//!
//! All functions accept paths in any common form (`&str`, `String`, `&Path`,
//! `PathBuf`, `OsString`, ...) via [`AsRef`].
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
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name in `path` has the extension `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot, e.g. `"txt"`. The extension is taken
/// from the final path component as defined by [`Path::extension`], so
/// `archive.tar.gz` has extension `gz` and the dotfile `.bashrc` has none.
///
/// A path with no extension never matches. This includes a file name ending in
/// a bare dot (`notes.`), and an empty `ext` never matches anything.
///
/// Non-ASCII characters are compared exactly; only ASCII letters are folded.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(has_extension("/var/log/app.Log", "LOG"));
/// assert!(!has_extension("archive.tar.gz", "tar"));
/// assert!(!has_extension("Makefile", "txt"));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<OsStr>) -> bool {
    let ext = ext.as_ref();
    if ext.is_empty() {
        return false;
    }
    path.as_ref()
        .extension()
        .is_some_and(|actual| actual.eq_ignore_ascii_case(ext))
}

/// Counts the lines in the file at `path`.
///
/// A line is a sequence of bytes terminated by `\n`; a final line without a
/// trailing newline still counts. An empty file has 0 lines. `\r\n` line
/// endings are handled naturally. The file does not need to be valid UTF-8,
/// and it is read in a streaming fashion, so large files are fine.
///
/// # Errors
///
/// Returns a [`CountLinesError`] if the file cannot be opened or a read fails
/// (for example, it does not exist, permission is denied, or `path` is a
/// directory). The error records the offending path.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let dir = std::env::temp_dir().join(format!("pathkit-doc-{}", std::process::id()));
/// # std::fs::create_dir_all(&dir)?;
/// let file = dir.join("three.txt");
/// std::fs::write(&file, "a\nb\nc")?;
/// assert_eq!(pathkit::count_lines(&file)?, 3);
/// # std::fs::remove_dir_all(&dir)?;
/// # Ok(())
/// # }
/// ```
pub fn count_lines(path: impl AsRef<Path>) -> Result<u64, CountLinesError> {
    let path = path.as_ref();
    count_lines_in(path).map_err(|source| CountLinesError::new(path, source))
}

fn count_lines_in(path: &Path) -> io::Result<u64> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut lines: u64 = 0;
    let mut last_byte = None;
    loop {
        let buf = match reader.fill_buf() {
            Ok([]) => break,
            Ok(buf) => buf,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        lines += bytecount(buf);
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    if last_byte.is_some_and(|b| b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

#[expect(
    clippy::naive_bytecount,
    reason = "avoids a dependency; fast enough for line counting"
)]
fn bytecount(buf: &[u8]) -> u64 {
    // `usize` -> `u64` never truncates on supported platforms.
    buf.iter().filter(|&&b| b == b'\n').count() as u64
}

/// Returns the part of `path` below `base`, or `None` if `path` is not inside `base`.
///
/// The comparison is lexical and component by component; the filesystem is
/// never touched. Consequently:
///
/// - Redundant separators and interior `.` components are ignored
///   (`/srv//app/./logs` is inside `/srv/app`).
/// - Partial component matches do not count (`/srv/application` is *not*
///   inside `/srv/app`).
/// - `..` components and symlinks are **not** resolved; canonicalize the
///   inputs first if that matters.
/// - An absolute path is never inside a relative base, and vice versa.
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
    path.as_ref()
        .strip_prefix(base.as_ref())
        .ok()
        .map(Path::to_path_buf)
}

/// Error returned by [`count_lines`] when the file cannot be read.
///
/// Use [`path`](Self::path) to see which file failed and
/// [`kind`](Self::kind) or [`Error::source`](std::error::Error::source) to
/// inspect the underlying I/O error.
#[derive(Debug)]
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

    /// The kind of the underlying I/O error.
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.source.kind()
    }

    /// Returns `true` if the file does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        self.kind() == io::ErrorKind::NotFound
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated if backtraces are enabled (e.g. `RUST_BACKTRACE=1`).
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for CountLinesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "failed to count lines in '{}': {}",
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
