use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named `u64` counters.
///
/// Cloning a registry is cheap and yields a handle to the *same* counters, so one
/// registry can be created at startup and shared with every component that records
/// metrics.
///
/// Counters are created on first increment. Incrementing an existing counter only takes
/// a shared lock, so concurrent updates to known counters do not block each other.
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
/// assert_eq!(registry.value("never.incremented"), 0);
/// ```
#[derive(Clone, Default)]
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
    /// Counters saturate at [`u64::MAX`] instead of wrapping around.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let name = name.as_ref();

        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                add_saturating(counter, by);
                return;
            }
        }

        let mut counters = self
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        // Another thread may have created the counter between dropping the read lock
        // and acquiring the write lock; `entry` handles both cases.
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
        let mut entries: Vec<_> = counters
            .iter()
            .map(|(name, counter)| (name.as_str(), counter.load(Ordering::Relaxed)))
            .collect();
        entries.sort_unstable_by_key(|&(name, _)| name);

        f.debug_struct("MetricsRegistry")
            .field("counters", &DebugMap(&entries))
            .finish()
    }
}

/// Formats sorted `(name, value)` pairs as a map.
struct DebugMap<'a>(&'a [(&'a str, u64)]);

impl fmt::Debug for DebugMap<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.0.iter().copied()).finish()
    }
}

fn add_saturating(counter: &AtomicU64, by: u64) {
    // The closure always returns `Some`, so `fetch_update` cannot fail.
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some(current.saturating_add(by))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_counter_is_zero() {
        let registry = MetricsRegistry::new();
        assert_eq!(registry.value("missing"), 0);
    }

    #[test]
    fn reading_does_not_create_counter() {
        let registry = MetricsRegistry::new();
        let _ = registry.value("missing");
        assert_eq!(format!("{registry:?}"), "MetricsRegistry { counters: {} }");
    }

    #[test]
    fn increment_accumulates() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 1);
        registry.increment("a", 41);
        assert_eq!(registry.value("a"), 42);
    }

    #[test]
    fn increment_by_zero_creates_counter_at_zero() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 0);
        assert_eq!(registry.value("a"), 0);
        assert_eq!(
            format!("{registry:?}"),
            "MetricsRegistry { counters: {\"a\": 0} }"
        );
    }

    #[test]
    fn counters_are_independent() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 1);
        registry.increment("b", 2);
        assert_eq!(registry.value("a"), 1);
        assert_eq!(registry.value("b"), 2);
    }

    #[test]
    fn accepts_owned_and_borrowed_names() {
        let registry = MetricsRegistry::new();
        registry.increment(String::from("a"), 1);
        registry.increment("a", 1);
        assert_eq!(registry.value(String::from("a")), 2);
    }

    #[test]
    fn clones_share_counters() {
        let registry = MetricsRegistry::new();
        let clone = registry.clone();
        clone.increment("a", 3);
        assert_eq!(registry.value("a"), 3);
    }

    #[test]
    fn increment_saturates() {
        let registry = MetricsRegistry::new();
        registry.increment("a", u64::MAX - 1);
        registry.increment("a", 5);
        assert_eq!(registry.value("a"), u64::MAX);
    }

    #[test]
    fn debug_lists_counters_sorted() {
        let registry = MetricsRegistry::new();
        registry.increment("b", 2);
        registry.increment("a", 1);
        assert_eq!(
            format!("{registry:?}"),
            "MetricsRegistry { counters: {\"a\": 1, \"b\": 2} }"
        );
    }

    #[test]
    fn concurrent_increments_are_not_lost() {
        const THREADS: u64 = 8;
        const ITERATIONS: u64 = 10_000;

        let registry = MetricsRegistry::new();
        std::thread::scope(|s| {
            for t in 0..THREADS {
                let registry = &registry;
                s.spawn(move || {
                    for _ in 0..ITERATIONS {
                        // Shared counter contended by all threads, plus one that each
                        // thread races to create.
                        registry.increment("shared", 1);
                        registry.increment(format!("thread.{t}"), 1);
                    }
                });
            }
        });

        assert_eq!(registry.value("shared"), THREADS * ITERATIONS);
        for t in 0..THREADS {
            assert_eq!(registry.value(format!("thread.{t}")), ITERATIONS);
        }
    }

    #[test]
    fn concurrent_creation_of_same_counter_is_not_lost() {
        const THREADS: u64 = 16;

        // Repeat to give threads many chances to race on creating a fresh counter.
        for round in 0..200 {
            let registry = MetricsRegistry::new();
            let name = format!("fresh.{round}");
            std::thread::scope(|s| {
                for _ in 0..THREADS {
                    s.spawn(|| registry.increment(&name, 1));
                }
            });
            assert_eq!(registry.value(&name), THREADS);
        }
    }
}
