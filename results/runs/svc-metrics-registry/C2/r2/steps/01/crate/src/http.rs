use crate::MetricsRegistry;

/// Records HTTP request activity into a [`MetricsRegistry`].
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
/// assert_eq!(registry.value("http.requests"), 1);
/// assert_eq!(registry.value("http.path./health"), 1);
/// ```
#[derive(Clone, Debug)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates a layer that records into `registry`.
    ///
    /// The layer shares the registry's counters; it does not copy them.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a request for `path`.
    ///
    /// Increments `http.requests` and `http.path.<path>` by one each.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        self.registry.increment("http.requests", 1);
        self.registry
            .increment(format!("http.path.{}", path.as_ref()), 1);
    }
}
