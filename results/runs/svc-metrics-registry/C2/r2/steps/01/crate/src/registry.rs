use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named counters.
///
/// Counters are created on first use and start at 0. Cloning a registry is cheap and yields a
/// handle to the same counters, so a single registry can be shared by every component of an
/// application.
///
/// Counters saturate at [`u64::MAX`] instead of wrapping around.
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
#[derive(Clone, Default)]
pub struct MetricsRegistry {
    counters: Arc<RwLock<HashMap<String, AtomicU64>>>,
}

// The lock only guards the map's structure; counter values are atomics and every mutation
// leaves the map consistent, so recovering from a poisoned lock is sound.
impl MetricsRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    ///
    /// The counter saturates at [`u64::MAX`].
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        // Fast path: the counter already exists, so a shared lock is enough.
        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                add_saturating(counter, by);
                return;
            }
        }

        // Slow path: another thread may have inserted the counter in the meantime, which
        // `entry` handles.
        let mut counters = self
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let counter = counters.entry(name.to_owned()).or_default();
        add_saturating(counter, by);
    }

    /// Returns the value of the counter called `name`, or 0 if it was never incremented.
    #[must_use]
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        self.counters
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name.as_ref())
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

impl fmt::Debug for MetricsRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        let mut map = f.debug_map();
        for (name, counter) in counters.iter() {
            map.entry(name, &counter.load(Ordering::Relaxed));
        }
        map.finish()
    }
}

fn add_saturating(counter: &AtomicU64, by: u64) {
    if by == 0 {
        return;
    }
    // The closure always returns `Some`, so `fetch_update` cannot fail.
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some(current.saturating_add(by))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saturates_instead_of_wrapping() {
        let registry = MetricsRegistry::new();
        registry.increment("c", u64::MAX - 1);
        registry.increment("c", 5);
        assert_eq!(registry.value("c"), u64::MAX);
    }

    #[test]
    fn increment_by_zero_creates_counter_at_zero() {
        let registry = MetricsRegistry::new();
        registry.increment("c", 0);
        assert_eq!(registry.value("c"), 0);
        assert!(format!("{registry:?}").contains("\"c\": 0"));
    }

    #[test]
    fn recovers_from_poisoned_lock() {
        let registry = MetricsRegistry::new();
        registry.increment("c", 1);
        let clone = registry.clone();
        let _ = std::thread::spawn(move || {
            let _guard = clone
                .counters
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            panic!("poison the lock");
        })
        .join();
        assert!(registry.counters.is_poisoned());

        registry.increment("c", 1);
        registry.increment("d", 1);
        assert_eq!(registry.value("c"), 2);
        assert_eq!(registry.value("d"), 1);
    }
}
