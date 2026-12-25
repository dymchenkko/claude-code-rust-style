use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// A shared collection of named `u64` counters.
///
/// Cloning a `MetricsRegistry` yields another handle to the *same* counters,
/// so clones can be passed to components and threads freely.
///
/// Counters start at 0 and wrap around on overflow.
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
    // The std hasher is kept on purpose: names include request paths, which
    // are attacker-controlled, so DoS-resistant hashing is warranted.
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
    /// # Panics
    ///
    /// Panics if the internal lock was poisoned by a panic on another thread.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        // Fast path: the counter already exists, a shared lock suffices.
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

        // Slow path: another thread may have created the counter in between,
        // which `entry` handles.
        let mut counters = self
            .counters
            .write()
            .expect("metrics registry lock poisoned");
        counters
            .entry(name.to_owned())
            .or_default()
            .fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the value of the counter called `name`, or 0 if it was never incremented.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock was poisoned by a panic on another thread.
    #[must_use]
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        self.counters
            .read()
            .expect("metrics registry lock poisoned")
            .get(name.as_ref())
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}
