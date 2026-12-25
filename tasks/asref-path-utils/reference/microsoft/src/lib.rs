//! Filesystem path helpers.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines: `impl AsRef<_>`
//! parameters (M-IMPL-ASREF).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// True if `path`'s extension equals `ext`, ignoring ASCII case.
pub fn has_extension(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool {
    path.as_ref()
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext.as_ref()))
}

/// Counts the lines in the file at `path`.
///
/// # Errors
///
/// Returns the I/O error if the file cannot be read.
pub fn count_lines(path: impl AsRef<Path>) -> io::Result<usize> {
    Ok(fs::read_to_string(path)?.lines().count())
}

/// Returns `path` relative to `base`, or `None` if it is not inside `base`.
pub fn relative_to(path: impl AsRef<Path>, base: impl AsRef<Path>) -> Option<PathBuf> {
    path.as_ref().strip_prefix(base).ok().map(Path::to_path_buf)
}
