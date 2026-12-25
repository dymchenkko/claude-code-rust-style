//! Filesystem path helpers.
//!
//! This crate offers small, dependency-free helpers for common path chores:
//!
//! - [`has_extension`] checks a file extension, ignoring ASCII case.
//! - [`relative_to`] strips a base directory from a path, purely lexically.
//! - [`count_lines`] counts the lines of a file on disk.
//!
//! All functions accept anything that implements [`AsRef<Path>`], so `&str`,
//! `String`, `&Path`, `PathBuf`, `OsString` and similar work directly.
//! Only [`count_lines`] touches the filesystem; the other helpers operate on
//! the path's components alone and never resolve symlinks or `..`.
//!
//! # Examples
//!
//! ```
//! use std::path::Path;
//!
//! assert!(pathkit::has_extension("report.TXT", "txt"));
//! assert_eq!(
//!     pathkit::relative_to("/srv/app/logs/a.log", "/srv/app"),
//!     Some(Path::new("logs/a.log").to_path_buf()),
//! );
//! ```

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name's extension equals `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot, e.g. `"txt"`. The extension is the
/// part of the file name after the last `.`, as defined by [`Path::extension`];
/// so `archive.tar.gz` has extension `gz`, and dot-files like `.bashrc` have
/// none. A path without an extension (including a name ending in a bare `.`)
/// never matches, not even an empty `ext`.
///
/// Non-UTF-8 paths are supported; their extension bytes are compared as-is.
///
/// # Examples
///
/// ```
/// use pathkit::has_extension;
///
/// assert!(has_extension("report.TXT", "txt"));
/// assert!(has_extension("/var/log/app.Log", "LOG"));
/// assert!(!has_extension("archive.tar.gz", "tar"));
/// assert!(!has_extension("Makefile", ""));
/// ```
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool {
    let ext = ext.as_ref();
    match path.as_ref().extension() {
        Some(actual) if !actual.is_empty() => actual
            .as_encoded_bytes()
            .eq_ignore_ascii_case(ext.as_bytes()),
        _ => false,
    }
}

/// Reads the file at `path` and returns its number of lines.
///
/// Lines are terminated by `\n` (so `\r\n` files count correctly). A final
/// line without a trailing newline still counts, and an empty file has zero
/// lines. The file is streamed in chunks and need not be valid UTF-8.
///
/// # Errors
///
/// Returns the underlying [`io::Error`] if the file cannot be opened or read,
/// for example because it does not exist, permission is denied, or `path`
/// is a directory.
///
/// # Examples
///
/// ```no_run
/// # fn main() -> std::io::Result<()> {
/// let lines = pathkit::count_lines("Cargo.toml")?;
/// println!("{lines} lines");
/// # Ok(())
/// # }
/// ```
pub fn count_lines(path: impl AsRef<Path>) -> io::Result<usize> {
    // Chunk size for streaming reads; large enough to amortize syscalls,
    // small enough to stay cheap on the stack.
    const CHUNK_SIZE: usize = 8 * 1024;

    let mut file = File::open(path)?;
    let mut buf = [0_u8; CHUNK_SIZE];
    let mut lines = 0;
    let mut last = None;

    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let chunk = &buf[..n];
        #[expect(
            clippy::naive_bytecount,
            reason = "avoids a dependency; fast enough for typical files"
        )]
        let newlines = chunk.iter().filter(|&&b| b == b'\n').count();
        lines += newlines;
        last = chunk.last().copied();
    }

    // An unterminated final line still counts.
    if last.is_some_and(|b| b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// Returns the part of `path` below `base`, or `None` if `path` is not inside `base`.
///
/// The comparison is lexical and component-wise: no filesystem access takes
/// place, symlinks are not followed and `..` is not resolved. Because whole
/// components are compared, `/srv/application` is *not* inside `/srv/app`,
/// while redundant separators and trailing slashes are ignored. Absolute and
/// relative paths never match each other. A path relative to itself yields
/// the empty path.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
/// use pathkit::relative_to;
///
/// assert_eq!(relative_to("/srv/app/logs/a.log", "/srv/app"), Some(PathBuf::from("logs/a.log")));
/// assert_eq!(relative_to("/srv/app", "/srv/app/"), Some(PathBuf::new()));
/// assert_eq!(relative_to("/srv/application", "/srv/app"), None);
/// ```
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref().strip_prefix(base).ok().map(Path::to_path_buf)
}
