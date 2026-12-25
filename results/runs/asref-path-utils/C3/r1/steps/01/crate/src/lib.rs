//! Filesystem path helpers.
//!
//! This crate provides small, focused helpers for working with paths:
//!
//! - [`has_extension`] checks a file's extension, ignoring ASCII case.
//! - [`count_lines`] counts the lines in a file.
//! - [`relative_to`] strips a base directory from a path, purely lexically.
//!
//! All functions accept anything that converts to a [`Path`] (`&str`,
//! `String`, `&Path`, `PathBuf`, `OsString`, ...). Only [`count_lines`]
//! touches the filesystem; the other helpers operate on the path text alone
//! and never resolve symlinks, `.` or `..`.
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
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Returns `true` if the file name's extension equals `ext`, ignoring ASCII case.
///
/// `ext` is given without the leading dot, e.g. `"txt"`. The extension is
/// determined like [`Path::extension`]: the part of the file name after the
/// last `.`, so `archive.tar.gz` has extension `gz` and dotfiles such as
/// `.bashrc` have no extension.
///
/// A path without an extension never matches, including file names ending
/// in a bare dot (`notes.`). Consequently an empty `ext` never matches.
/// Non-UTF-8 paths are supported; only ASCII letters are compared
/// case-insensitively.
///
/// # Examples
///
/// ```
/// assert!(pathkit::has_extension("docs/report.TXT", "txt"));
/// assert!(!pathkit::has_extension("docs/report", "txt"));
/// assert!(!pathkit::has_extension("archive.tar.gz", "tar"));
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
/// Lines are terminated by `\n` (so `\r\n` endings count once). A final line
/// without a trailing newline still counts, and an empty file has 0 lines.
/// The file is streamed, not loaded into memory at once, and its content
/// does not need to be valid UTF-8.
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
///
/// # Errors
///
/// Returns an [`io::Error`] if the file cannot be opened (e.g. it does not
/// exist, permission is denied, or `path` is a directory) or if reading it
/// fails.
pub fn count_lines(path: impl AsRef<Path>) -> io::Result<usize> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut lines = 0;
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
            reason = "avoids a dependency for a small helper"
        )]
        let newlines = buf.iter().filter(|&&b| b == b'\n').count();
        lines += newlines;
        last_byte = buf.last().copied();
        let len = buf.len();
        reader.consume(len);
    }
    if last_byte.is_some_and(|b| b != b'\n') {
        lines += 1;
    }
    Ok(lines)
}

/// Returns the part of `path` below `base`, or `None` if `path` is not inside `base`.
///
/// The comparison is lexical and component by component; the filesystem is
/// never accessed. This means `/srv/application` is *not* inside `/srv/app`,
/// redundant separators and trailing slashes are ignored, and `..` or
/// symlinks are not resolved. Both paths should be in the same form (both
/// absolute or both relative) to be meaningfully compared.
///
/// A path relative to itself is the empty path.
///
/// Because `..` is not resolved, `/srv/app/../etc` is considered inside
/// `/srv/app` (yielding `../etc`). Do not use this function alone as a
/// security boundary for untrusted paths; canonicalize them first.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// assert_eq!(
///     pathkit::relative_to("/srv/app/logs/a.log", "/srv/app"),
///     Some(PathBuf::from("logs/a.log")),
/// );
/// assert_eq!(pathkit::relative_to("/srv/app", "/srv/app"), Some(PathBuf::new()));
/// assert_eq!(pathkit::relative_to("/etc/hosts", "/srv/app"), None);
/// ```
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref().strip_prefix(base).ok().map(Path::to_path_buf)
}
