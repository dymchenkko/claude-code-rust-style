use crate::MetricsRegistry;

/// Records HTTP request metrics into a [`MetricsRegistry`].
///
/// Each handled request increments `http.requests` and `http.path.<path>`.
///
/// Cloning is cheap; clones record into the same registry.
///
/// # Examples
///
/// ```
/// use metrics::{HttpLayer, MetricsRegistry};
///
/// let registry = MetricsRegistry::new();
/// let http = HttpLayer::new(&registry);
///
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
    /// Creates an HTTP layer that records into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a request for `path`.
    ///
    /// Increments `http.requests` and `http.path.<path>` by one.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        self.registry.increment("http.requests", 1);
        self.registry
            .increment(format!("http.path.{}", path.as_ref()), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_total_and_per_path() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);

        http.handle_request("/health");
        http.handle_request("/health");
        http.handle_request(String::from("/users"));

        assert_eq!(registry.value("http.requests"), 3);
        assert_eq!(registry.value("http.path./health"), 2);
        assert_eq!(registry.value("http.path./users"), 1);
        assert_eq!(registry.value("http.path./other"), 0);
    }

    #[test]
    fn layers_sharing_a_registry_aggregate() {
        let registry = MetricsRegistry::new();
        let a = HttpLayer::new(&registry);
        let b = a.clone();

        a.handle_request("/x");
        b.handle_request("/x");

        assert_eq!(registry.value("http.requests"), 2);
        assert_eq!(registry.value("http.path./x"), 2);
    }
}
