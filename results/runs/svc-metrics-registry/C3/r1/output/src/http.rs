use crate::MetricsRegistry;

/// Records HTTP request metrics into a [`MetricsRegistry`].
///
/// Each handled request increments `http.requests` and `http.path.<path>`.
///
/// # Examples
///
/// ```
/// use metrics::{HttpLayer, MetricsRegistry};
///
/// let registry = MetricsRegistry::new();
/// let http = HttpLayer::new(&registry);
/// http.handle_request("/health");
///
/// assert_eq!(registry.value("http.path./health"), 1);
/// ```
#[derive(Debug, Clone)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates a layer that records into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records one request for `path`.
    ///
    /// # Panics
    ///
    /// Panics if the registry's internal lock was poisoned.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        self.registry.increment("http.requests", 1);
        self.registry
            .increment(format!("http.path.{}", path.as_ref()), 1);
    }
}
