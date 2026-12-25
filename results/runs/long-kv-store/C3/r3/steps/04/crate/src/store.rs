//! The in-memory key-value [`Store`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::batch::Op;
use crate::clock::Clock;
use crate::format;
use crate::{Batch, BatchError, PersistError};

/// One stored value and the time it stops being visible.
#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// Clock time in milliseconds at which the entry expires, or `None` if it never does.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|deadline| now < deadline)
    }
}

/// An in-memory map from string keys to byte values, with optional per-key expiry.
///
/// Expiry is measured with the [`Clock`] passed to [`Store::new`]. An entry set with a
/// time-to-live of `ttl` at clock time `t` is visible while the clock reads less than
/// `t + ttl` and expired from then on. Expiry has millisecond resolution; sub-millisecond
/// parts of a `ttl` are truncated, so a `ttl` below one millisecond expires immediately.
///
/// Expired entries are invisible to every method, but they keep occupying memory until
/// the key is overwritten with [`set`](Store::set) / [`set_with_ttl`](Store::set_with_ttl)
/// or removed with [`delete`](Store::delete).
///
/// A store can be written to a file with [`save`](Store::save) and read back with
/// [`load`](Store::load). Several changes can be applied atomically with
/// [`apply`](Store::apply).
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use kvlite::Store;
/// use kvlite::clock::ManualClock;
///
/// let clock = ManualClock::new();
/// let mut store = Store::new(clock.clone());
///
/// store.set("config", b"v1");
/// store.set_with_ttl("session", b"token", Duration::from_secs(30));
/// assert_eq!(store.len(), 2);
///
/// clock.advance_millis(30_000);
/// assert_eq!(store.get("session"), None);
/// assert_eq!(store.get("config"), Some(b"v1".to_vec()));
/// assert_eq!(store.len(), 1);
/// ```
#[derive(Debug)]
pub struct Store<C> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that measures expiry with `clock`.
    ///
    /// Use [`SystemClock`](crate::clock::SystemClock) in production and
    /// [`ManualClock`](crate::clock::ManualClock) to control time in tests.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
        }
    }

    /// Stores `value` under `key` with no expiry.
    ///
    /// Any previous value for `key` is replaced, and any previous expiry is cleared.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Any previous value and expiry for `key` are replaced. A `ttl` so large that the
    /// deadline would overflow the clock's range is treated as never expiring.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let ttl_millis = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX);
        let expires_at = self.clock.now_millis().checked_add(ttl_millis);
        self.insert(key.into(), value.into(), expires_at);
    }

    /// Returns a copy of the value stored under `key`, or `None` if it is missing or expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone())
    }

    /// Removes `key`, returning whether a live (unexpired) value was removed.
    ///
    /// An expired entry for `key` is also discarded, but `false` is returned.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This inspects every stored entry, so it runs in time linear in the number of
    /// entries, including expired ones not yet removed.
    #[must_use]
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now))
            .count()
    }

    /// Returns `true` if the store holds no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|entry| entry.is_live(now))
    }

    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// Puts behave like [`set`](Store::set). A removal requires `key` to have a live value
    /// at that point in the batch, taking earlier changes in the same batch into account:
    /// a key put earlier can be removed, and a key removed earlier cannot be removed again.
    /// Expiry is judged at a single instant, read from the clock once when `apply` starts.
    ///
    /// An empty batch succeeds and changes nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] naming the key and position of the first removal that has
    /// no live value. The store is then left exactly as it was.
    pub fn apply(&mut self, batch: Batch) -> Result<(), BatchError> {
        let now = self.clock.now_millis();
        self.check(&batch, now)?;
        for op in batch.into_ops() {
            match op {
                Op::Put { key, value } => self.insert(key, value, None),
                Op::Remove { key } => {
                    // Also discards an expired entry left behind under this key.
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    /// Verifies that every removal in `batch` would find a live value, without changing
    /// the store.
    fn check(&self, batch: &Batch, now: u64) -> Result<(), BatchError> {
        // Liveness of keys touched so far by the batch, overriding the stored state.
        let mut touched: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops().iter().enumerate() {
            match op {
                Op::Put { key, .. } => {
                    touched.insert(key, true);
                }
                Op::Remove { key } => {
                    let live = touched.get(key.as_str()).copied().unwrap_or_else(|| {
                        self.entries
                            .get(key)
                            .is_some_and(|entry| entry.is_live(now))
                    });
                    if !live {
                        return Err(BatchError::missing_key(key.clone(), index));
                    }
                    touched.insert(key, false);
                }
            }
        }
        Ok(())
    }

    /// Writes all live keys, their values and their remaining time-to-live to `path`.
    ///
    /// Expired entries are not written. A key with `n` milliseconds left when saved will
    /// have `n` milliseconds left when [loaded](Store::load), however much time passes in
    /// between.
    ///
    /// The file is replaced atomically: the snapshot is written to a temporary file next
    /// to `path` (named `.<file name>.tmp`) and renamed over `path`, so a crash or error
    /// mid-save leaves any previous file intact. Concurrent saves to the same path are
    /// not supported. The snapshot is built in memory before writing.
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] if the file cannot be written. It reports
    /// [`is_not_found`](PersistError::is_not_found) if the directory does not exist, and
    /// [`is_io`](PersistError::is_io) for every other I/O failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// # fn main() -> Result<(), kvlite::PersistError> {
    /// let path = std::env::temp_dir().join(format!("kvlite-doc-{}.kvlite", std::process::id()));
    ///
    /// let mut store = Store::new(SystemClock);
    /// store.set("user:1", b"\x00\xffraw bytes");
    /// store.save(&path)?;
    ///
    /// let loaded = Store::load(&path, SystemClock)?;
    /// assert_eq!(loaded.get("user:1"), Some(b"\x00\xffraw bytes".to_vec()));
    /// # std::fs::remove_file(&path).unwrap();
    /// # Ok(())
    /// # }
    /// ```
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        let path = path.as_ref();
        let now = self.clock.now_millis();
        let live: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.is_live(now))
            .map(|(key, entry)| {
                let remaining = entry.expires_at.map(|deadline| deadline - now);
                (key.as_str(), entry.value.as_slice(), remaining)
            })
            .collect();
        let data = format::encode(live.into_iter());
        write_atomically(path, &data).map_err(|e| PersistError::io(path, e))
    }

    /// Reads a file written by [`save`](Store::save) into a new store that uses `clock`.
    ///
    /// Each key's remaining time-to-live is counted from the moment of loading, measured
    /// with `clock`.
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] describing which of these happened:
    ///
    /// - [`is_not_found`](PersistError::is_not_found): `path` does not exist.
    /// - [`is_io`](PersistError::is_io): any other failure to read the file.
    /// - [`is_truncated`](PersistError::is_truncated): the file ends early.
    /// - [`is_corrupt`](PersistError::is_corrupt): the file is not a valid snapshot.
    /// - [`is_unsupported_version`](PersistError::is_unsupported_version): the file was
    ///   written in a format version this build cannot read.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, PersistError> {
        let path = path.as_ref();
        let data = fs::read(path).map_err(|e| PersistError::io(path, e))?;
        let records = format::decode(&data).map_err(|e| PersistError::decode(path, e))?;

        let now = clock.now_millis();
        let entries = records
            .into_iter()
            .map(|record| {
                let entry = Entry {
                    value: record.value,
                    expires_at: record.ttl_millis.and_then(|ttl| now.checked_add(ttl)),
                };
                (record.key, entry)
            })
            .collect();
        Ok(Self { clock, entries })
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

/// Writes `data` to a temporary sibling of `path`, flushes it to disk, then renames it
/// over `path`. The temporary file is removed if any step fails.
fn write_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = temp_path(path)?;
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        // Best effort: the original error is more useful than a cleanup failure.
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".tmp");
    Ok(path.with_file_name(tmp_name))
}
