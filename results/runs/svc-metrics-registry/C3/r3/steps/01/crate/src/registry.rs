use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// A shared, thread-safe collection of named `u64` counters.
///
/// Cloning a registry is cheap and yields a handle to the *same* counters, so
/// a single registry can be handed to many components and threads.
///
/// Counters are created lazily on first increment. Incrementing an existing
/// counter only takes a shared read lock plus an atomic add, so concurrent
/// updates to existing counters do not block each other. Counters saturate
/// at [`u64::MAX`] instead of wrapping.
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
#[derive(Clone, Debug, Default)]
pub struct MetricsRegistry {
    counters: Arc<RwLock<HashMap<String, AtomicU64>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    ///
    /// The counter saturates at [`u64::MAX`].
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        // Fast path: the counter already exists, a shared lock suffices.
        {
            let counters = self
                .counters
                .read()
                .expect("metrics registry lock poisoned");
            if let Some(counter) = counters.get(name) {
                add_saturating(counter, by);
                return;
            }
        }

        // Slow path: another thread may have inserted the counter between
        // releasing the read lock and acquiring the write lock, so `entry`
        // re-checks before inserting.
        let mut counters = self
            .counters
            .write()
            .expect("metrics registry lock poisoned");
        let counter = counters.entry(name.to_owned()).or_default();
        add_saturating(counter, by);
    }

    /// Returns the current value of the counter called `name`.
    ///
    /// Returns 0 if the counter was never incremented.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    #[must_use]
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        self.counters
            .read()
            .expect("metrics registry lock poisoned")
            .get(name.as_ref())
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

/// Adds `by` to `counter`, clamping at [`u64::MAX`] rather than wrapping.
fn add_saturating(counter: &AtomicU64, by: u64) {
    // Counters are independent and carry no synchronization duties for other
    // memory, so `Relaxed` is sufficient; the closure never returns `None`, so
    // the result is always `Ok`.
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some(current.saturating_add(by))
    });
}
