//! An embeddable key-value store (final state after all four steps).

pub mod clock;

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use clock::Clock;

// ------------------------------------------------------------------ step 1: store with TTL

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    value: Vec<u8>,
    /// Absolute expiry in clock milliseconds; `None` never expires.
    expires_at: Option<u64>,
}

/// A key-value store with optional per-key expiry.
#[derive(Debug, Clone)]
pub struct Store<C> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store.
    pub fn new(clock: C) -> Self {
        Self { clock, entries: HashMap::new() }
    }

    fn is_live(&self, entry: &Entry) -> bool {
        entry.expires_at.is_none_or(|at| self.clock.now_millis() < at)
    }

    /// Stores a value that never expires.
    pub fn set(&mut self, key: &str, value: Vec<u8>) {
        self.entries.insert(key.to_string(), Entry { value, expires_at: None });
    }

    /// Stores a value that expires after `ttl`.
    pub fn set_with_ttl(&mut self, key: &str, value: Vec<u8>, ttl: Duration) {
        let ttl_millis = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX);
        let expires_at = Some(self.clock.now_millis().saturating_add(ttl_millis));
        self.entries.insert(key.to_string(), Entry { value, expires_at });
    }

    /// The live value for `key`.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.entries.get(key).filter(|e| self.is_live(e)).map(|e| e.value.clone())
    }

    /// Removes `key`; returns whether a live value was removed.
    pub fn delete(&mut self, key: &str) -> bool {
        match self.entries.remove(key) {
            Some(entry) => self.is_live(&entry),
            None => false,
        }
    }

    /// Number of live keys.
    pub fn len(&self) -> usize {
        self.entries.values().filter(|e| self.is_live(e)).count()
    }

    /// True if there are no live keys.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

// ------------------------------------------------------------------ step 2: snapshots

const MAGIC: &[u8; 4] = b"KVL1";
const NO_EXPIRY: u64 = u64::MAX;

/// What went wrong reading or writing a snapshot.
#[derive(Debug)]
#[non_exhaustive]
pub enum SnapshotError {
    /// The snapshot file does not exist.
    NotFound,
    /// Reading or writing failed.
    Io(io::Error),
    /// The file is not a valid snapshot (wrong header, truncated, or bad UTF-8 key).
    Corrupt,
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnapshotError::NotFound => f.write_str("snapshot file not found"),
            SnapshotError::Io(e) => write!(f, "snapshot I/O error: {e}"),
            SnapshotError::Corrupt => f.write_str("snapshot file is corrupted"),
        }
    }
}

impl std::error::Error for SnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SnapshotError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for SnapshotError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound { SnapshotError::NotFound } else { SnapshotError::Io(e) }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], SnapshotError> {
        if self.bytes.len() < n {
            return Err(SnapshotError::Corrupt);
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }

    fn u64(&mut self) -> Result<u64, SnapshotError> {
        let bytes: [u8; 8] = self.take(8)?.try_into().map_err(|_| SnapshotError::Corrupt)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn chunk(&mut self) -> Result<&[u8], SnapshotError> {
        let len = usize::try_from(self.u64()?).map_err(|_| SnapshotError::Corrupt)?;
        self.take(len)
    }
}

impl<C: Clock> Store<C> {
    /// Writes live keys and their remaining time-to-live to `path`.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError`] if the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), SnapshotError> {
        let now = self.clock.now_millis();
        let mut out = MAGIC.to_vec();
        let live: Vec<(&String, &Entry)> = self.entries.iter().filter(|(_, e)| self.is_live(e)).collect();
        out.extend((live.len() as u64).to_le_bytes());
        for (key, entry) in live {
            out.extend((key.len() as u64).to_le_bytes());
            out.extend(key.as_bytes());
            out.extend((entry.value.len() as u64).to_le_bytes());
            out.extend(&entry.value);
            let remaining = entry.expires_at.map_or(NO_EXPIRY, |at| at - now);
            out.extend(remaining.to_le_bytes());
        }
        fs::write(path, out)?;
        Ok(())
    }

    /// Reads a snapshot written by [`Store::save`].
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotError`] if the file is missing, unreadable, or corrupted.
    pub fn load(path: &Path, clock: C) -> Result<Self, SnapshotError> {
        let bytes = fs::read(path)?;
        let mut reader = Reader { bytes: &bytes };
        if reader.take(4)? != MAGIC {
            return Err(SnapshotError::Corrupt);
        }
        let now = clock.now_millis();
        let count = reader.u64()?;
        let mut entries = HashMap::new();
        for _ in 0..count {
            let key = String::from_utf8(reader.chunk()?.to_vec()).map_err(|_| SnapshotError::Corrupt)?;
            let value = reader.chunk()?.to_vec();
            let remaining = reader.u64()?;
            let expires_at = (remaining != NO_EXPIRY).then(|| now.saturating_add(remaining));
            entries.insert(key, Entry { value, expires_at });
        }
        if !reader.bytes.is_empty() {
            return Err(SnapshotError::Corrupt);
        }
        Ok(Self { clock, entries })
    }
}

// ------------------------------------------------------------------ step 3: batches

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

/// Changes applied together by [`Store::apply`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a write.
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        self.ops.push(Op::Put(key.to_string(), value));
    }

    /// Queues a removal.
    pub fn remove(&mut self, key: &str) {
        self.ops.push(Op::Remove(key.to_string()));
    }
}

/// A batch removed a key that had no live value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingKeyError {
    key: String,
}

impl MissingKeyError {
    /// The missing key.
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl fmt::Display for MissingKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "batch removes missing key {:?}", self.key)
    }
}

impl std::error::Error for MissingKeyError {}

impl<C: Clock + Clone> Store<C> {
    /// Applies all changes in order, or none.
    ///
    /// # Errors
    ///
    /// Returns [`MissingKeyError`] if a removal targets a key with no live value.
    pub fn apply(&mut self, batch: Batch) -> Result<(), MissingKeyError> {
        let mut staged = self.clone();
        for op in batch.ops {
            match op {
                Op::Put(key, value) => staged.set(&key, value),
                Op::Remove(key) => {
                    if !staged.delete(&key) {
                        return Err(MissingKeyError { key });
                    }
                }
            }
        }
        *self = staged;
        Ok(())
    }
}

// ------------------------------------------------------------------ step 4: sharing

/// A store shared between threads by reference, with hit/miss counters.
#[derive(Debug)]
pub struct SharedStore<C> {
    store: Mutex<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock + Clone> SharedStore<C> {
    /// Wraps `store`.
    pub fn new(store: Store<C>) -> Self {
        Self { store: Mutex::new(store), hits: AtomicU64::new(0), misses: AtomicU64::new(0) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Store<C>> {
        self.store.lock().expect("store lock poisoned")
    }

    /// The live value for `key`, counting a hit or miss.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.lock().get(key);
        let counter = if value.is_some() { &self.hits } else { &self.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores a value that never expires.
    pub fn set(&self, key: &str, value: Vec<u8>) {
        self.lock().set(key, value);
    }

    /// Applies a batch atomically.
    ///
    /// # Errors
    ///
    /// Returns [`MissingKeyError`] as [`Store::apply`] does.
    pub fn apply(&self, batch: Batch) -> Result<(), MissingKeyError> {
        self.lock().apply(batch)
    }

    /// Successful `get` calls.
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    /// Unsuccessful `get` calls.
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }
}
