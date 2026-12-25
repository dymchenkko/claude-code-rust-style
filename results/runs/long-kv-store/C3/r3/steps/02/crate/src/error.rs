//! The error type for saving and loading stores.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::format::DecodeError;

/// An error from [`Store::save`](crate::Store::save) or [`Store::load`](crate::Store::load).
///
/// Exactly one of [`is_not_found`](Self::is_not_found), [`is_io`](Self::is_io),
/// [`is_truncated`](Self::is_truncated), [`is_corrupt`](Self::is_corrupt) and
/// [`is_unsupported_version`](Self::is_unsupported_version) returns `true`.
///
/// # Examples
///
/// ```
/// use kvlite::Store;
/// use kvlite::clock::SystemClock;
///
/// let err = Store::load("/definitely/not/here.kvlite", SystemClock).unwrap_err();
/// if err.is_not_found() {
///     // First start: begin with an empty store.
/// }
/// ```
#[derive(Debug)]
pub struct PersistError {
    kind: Kind,
    path: PathBuf,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum Kind {
    NotFound(io::Error),
    Io(io::Error),
    Truncated { expected: u64, actual: u64 },
    Corrupt(&'static str),
    UnsupportedVersion(u16),
}

impl PersistError {
    pub(crate) fn io(path: &Path, err: io::Error) -> Self {
        let kind = if err.kind() == io::ErrorKind::NotFound {
            Kind::NotFound(err)
        } else {
            Kind::Io(err)
        };
        Self::with_kind(path, kind)
    }

    pub(crate) fn decode(path: &Path, err: DecodeError) -> Self {
        let kind = match err {
            DecodeError::Truncated { expected, actual } => Kind::Truncated { expected, actual },
            DecodeError::Corrupt(reason) => Kind::Corrupt(reason),
            DecodeError::UnsupportedVersion(v) => Kind::UnsupportedVersion(v),
        };
        Self::with_kind(path, kind)
    }

    fn with_kind(path: &Path, kind: Kind) -> Self {
        Self {
            kind,
            path: path.to_path_buf(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the file (or, when saving, its directory) does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, Kind::NotFound(_))
    }

    /// Returns `true` for any I/O failure other than [not found](Self::is_not_found).
    ///
    /// Examples are permission errors, the path being a directory, or a full disk.
    #[must_use]
    pub fn is_io(&self) -> bool {
        matches!(self.kind, Kind::Io(_))
    }

    /// Returns `true` if the file ends before the length its header declares.
    ///
    /// This typically means an incomplete copy or a write that was cut short.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, Kind::Truncated { .. })
    }

    /// Returns `true` if the file has the expected length but invalid contents.
    ///
    /// This includes files that are not kvlite snapshots at all, checksum mismatches,
    /// and trailing data after the snapshot.
    #[must_use]
    pub fn is_corrupt(&self) -> bool {
        matches!(self.kind, Kind::Corrupt(_))
    }

    /// Returns `true` if the file is a kvlite snapshot in a format this version cannot read.
    #[must_use]
    pub fn is_unsupported_version(&self) -> bool {
        matches!(self.kind, Kind::UnsupportedVersion(_))
    }

    /// Returns the path of the file being saved or loaded.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the underlying I/O error, if this is an I/O failure.
    #[must_use]
    pub fn io_error(&self) -> Option<&io::Error> {
        match &self.kind {
            Kind::NotFound(e) | Kind::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.kind {
            Kind::NotFound(e) => write!(f, "store file {path} not found: {e}")?,
            Kind::Io(e) => write!(f, "I/O error on store file {path}: {e}")?,
            Kind::Truncated { expected, actual } => write!(
                f,
                "store file {path} is truncated: expected {expected} bytes, found {actual}"
            )?,
            Kind::Corrupt(reason) => write!(f, "store file {path} is corrupt: {reason}")?,
            Kind::UnsupportedVersion(v) => write!(
                f,
                "store file {path} uses unsupported format version {v} (supported: {})",
                crate::format::VERSION
            )?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for PersistError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.io_error().map(|e| e as _)
    }
}
