use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named counters.
///
/// Counters are created on first use, start at 0, and only grow. Reading a counter that was
/// never incremented returns 0.
///
/// `MetricsRegistry` is a cheap handle around shared state: cloning it yields another handle to
/// the *same* counters, so it can be handed to many components and threads without wrapping it
/// in an [`Arc`].
///
/// # Examples
///
/// ```
/// use metrics::MetricsRegistry;
///
/// let registry = MetricsRegistry::new();
/// registry.increment("cache.hits", 2);
/// registry.increment("cache.hits", 3);
///
/// assert_eq!(registry.value("cache.hits"), 5);
/// assert_eq!(registry.value("cache.misses"), 0);
/// ```
#[derive(Debug, Clone, Default)]
pub struct MetricsRegistry {
    inner: Arc<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    // Counters are atomics so that the common case (incrementing an existing counter) only needs
    // a shared read lock; the write lock is taken only to insert a new name.
    //
    // Lock poisoning is recovered from rather than propagated: no code holding the lock can panic
    // midway through an update, so the map is never left inconsistent.
    counters: RwLock<HashMap<String, AtomicU64>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    ///
    /// The counter saturates at [`u64::MAX`] instead of wrapping around.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        {
            let counters = self
                .inner
                .counters
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                add_saturating(counter, by);
                return;
            }
        }

        let mut counters = self
            .inner
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        // Another thread may have inserted the counter between dropping the read lock and
        // acquiring the write lock; `entry` handles both cases.
        let counter = counters.entry(name.to_owned()).or_default();
        add_saturating(counter, by);
    }

    /// Returns the current value of the counter called `name`, or 0 if it was never incremented.
    #[must_use]
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        let counters = self
            .inner
            .counters
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        counters
            .get(name.as_ref())
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

fn add_saturating(counter: &AtomicU64, by: u64) {
    // The closure always returns `Some`, so `fetch_update` cannot fail.
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some(current.saturating_add(by))
    });
}
