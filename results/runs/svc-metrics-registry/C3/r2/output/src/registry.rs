use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// A shared, thread-safe collection of named `u64` counters.
///
/// Cloning a `MetricsRegistry` is cheap and produces a handle onto the same underlying counters;
/// increments made through any handle are visible through all of them.
///
/// Counters wrap on overflow past [`u64::MAX`].
///
/// # Examples
///
/// ```
/// use metrics::MetricsRegistry;
///
/// let registry = MetricsRegistry::new();
/// registry.increment("requests", 2);
/// registry.increment("requests", 3);
///
/// assert_eq!(registry.value("requests"), 5);
/// assert_eq!(registry.value("never.touched"), 0);
/// ```
#[derive(Debug, Clone, Default)]
pub struct MetricsRegistry {
    // The default (SipHash) hasher is kept deliberately: counter names may be derived from
    // untrusted input such as HTTP request paths.
    counters: Arc<RwLock<HashMap<String, AtomicU64>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at `0` if needed.
    ///
    /// Increments of existing counters only take a shared lock, so concurrent increments of
    /// already-known counters do not block each other.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, i.e. another thread panicked while holding it.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        {
            let counters = self
                .counters
                .read()
                .expect("metrics registry lock poisoned");
            if let Some(counter) = counters.get(name) {
                counter.fetch_add(by, Ordering::Relaxed);
                return;
            }
        }

        // Another thread may have inserted the counter between dropping the read lock and
        // acquiring the write lock; `entry` handles both cases.
        let mut counters = self
            .counters
            .write()
            .expect("metrics registry lock poisoned");
        counters
            .entry(name.to_owned())
            .or_default()
            .fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the current value of the counter called `name`, or `0` if it was never incremented.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, i.e. another thread panicked while holding it.
    #[must_use]
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        self.counters
            .read()
            .expect("metrics registry lock poisoned")
            .get(name.as_ref())
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}
