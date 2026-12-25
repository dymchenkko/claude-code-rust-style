use crate::MetricsRegistry;

/// Counter incremented once for every handled request.
const REQUESTS: &str = "http.requests";

/// Prefix of the per-path counters; the request path is appended verbatim.
const PATH_PREFIX: &str = "http.path.";

/// HTTP request handling that records request counts into a [`MetricsRegistry`].
///
/// For every request it increments `http.requests` and `http.path.<path>`.
///
/// Every distinct path creates a new counter that lives as long as the registry. If paths come
/// from untrusted clients, normalize or bound them before calling [`handle_request`](Self::handle_request).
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
#[derive(Debug, Clone)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates a layer recording into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Handles a request for `path`, incrementing `http.requests` and `http.path.<path>`.
    ///
    /// # Panics
    ///
    /// Panics if the registry's internal lock is poisoned.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        let path = path.as_ref();
        self.registry.increment(REQUESTS, 1);

        let mut name = String::with_capacity(PATH_PREFIX.len() + path.len());
        name.push_str(PATH_PREFIX);
        name.push_str(path);
        self.registry.increment(name, 1);
    }
}
