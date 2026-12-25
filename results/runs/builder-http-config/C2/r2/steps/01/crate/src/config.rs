//! [`ClientConfig`] and its builder.

use std::time::Duration;

use crate::error::{ConfigError, ErrorKind};

/// Describes how the HTTP client should connect.
///
/// A `ClientConfig` is immutable and always valid: every constructor validates its input and
/// returns a [`ConfigError`] if any setting is invalid.
///
/// | Setting | Default |
/// |---|---|
/// | [`timeout`](Self::timeout) | [`DEFAULT_TIMEOUT`](Self::DEFAULT_TIMEOUT) (30 s) |
/// | [`max_retries`](Self::max_retries) | [`DEFAULT_MAX_RETRIES`](Self::DEFAULT_MAX_RETRIES) (3) |
/// | [`user_agent`](Self::user_agent) | [`DEFAULT_USER_AGENT`](Self::DEFAULT_USER_AGENT) (`httpconf/0.1`) |
/// | [`proxy`](Self::proxy) | none |
/// | [`follow_redirects`](Self::follow_redirects) | `true` |
/// | [`headers`](Self::headers) | empty |
/// | [`pool_size`](Self::pool_size) | [`DEFAULT_POOL_SIZE`](Self::DEFAULT_POOL_SIZE) (10) |
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use httpconf::ClientConfig;
///
/// # fn main() -> Result<(), httpconf::ConfigError> {
/// let config = ClientConfig::builder("https://api.example.com")
///     .max_retries(5)
///     .proxy("http://proxy.internal:3128")
///     .build()?;
///
/// assert_eq!(config.max_retries(), 5);
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
/// assert_eq!(config.timeout(), Duration::from_secs(30)); // untouched default
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    base_url: String,
    timeout: Duration,
    max_retries: u32,
    user_agent: String,
    proxy: Option<String>,
    follow_redirects: bool,
    headers: Vec<(String, String)>,
    pool_size: usize,
}

impl ClientConfig {
    /// Default request timeout: 30 seconds.
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

    /// Default maximum number of retries: 3.
    pub const DEFAULT_MAX_RETRIES: u32 = 3;

    /// Upper bound for [`max_retries`](Self::max_retries); larger values are rejected.
    ///
    /// Unbounded retries can amplify load on a struggling server, so we cap them.
    pub const MAX_RETRIES_LIMIT: u32 = 10;

    /// Default `User-Agent` value: `httpconf/0.1`.
    pub const DEFAULT_USER_AGENT: &'static str = "httpconf/0.1";

    /// Default for whether HTTP redirects are followed: `true`.
    pub const DEFAULT_FOLLOW_REDIRECTS: bool = true;

    /// Default connection pool size: 10.
    pub const DEFAULT_POOL_SIZE: usize = 10;

    /// Creates a config for `base_url` with every optional setting at its default.
    ///
    /// To change optional settings, use [`ClientConfig::builder`] instead.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if `base_url` does not start with `http://` or `https://`.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.base_url(), "https://api.example.com");
    /// assert_eq!(config.pool_size(), 10);
    /// # Ok(())
    /// # }
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url`, with every optional setting at its default.
    ///
    /// Nothing is validated until [`ClientConfigBuilder::build`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::builder("http://localhost:8080")
    ///     .follow_redirects(false)
    ///     .build()?;
    /// assert!(!config.follow_redirects());
    /// # Ok(())
    /// # }
    /// ```
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url.into())
    }

    /// The base URL every request is resolved against.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Maximum time a request may take. Never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Maximum number of times a failed request is retried.
    /// Never exceeds [`MAX_RETRIES_LIMIT`](Self::MAX_RETRIES_LIMIT).
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Value sent in the `User-Agent` header.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Proxy URL to route requests through, if any.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers sent with every request, as `(name, value)` pairs in insertion order.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Maximum number of pooled connections. Never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for [`ClientConfig`], created with [`ClientConfig::builder`].
///
/// Each setter replaces the corresponding default; settings you don't touch keep their
/// defaults. Call [`build`](Self::build) to validate and obtain the finished config.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use httpconf::ClientConfig;
///
/// # fn main() -> Result<(), httpconf::ConfigError> {
/// let config = ClientConfig::builder("https://api.example.com")
///     .timeout(Duration::from_secs(10))
///     .max_retries(0)
///     .user_agent("billing-service/2.3")
///     .proxy("http://proxy.internal:3128")
///     .follow_redirects(false)
///     .header("Accept", "application/json")
///     .header("X-Team", "billing")
///     .pool_size(32)
///     .build()?;
///
/// assert_eq!(config.headers().len(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build()` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    fn new(base_url: String) -> Self {
        Self {
            config: ClientConfig {
                base_url,
                timeout: ClientConfig::DEFAULT_TIMEOUT,
                max_retries: ClientConfig::DEFAULT_MAX_RETRIES,
                user_agent: ClientConfig::DEFAULT_USER_AGENT.to_owned(),
                proxy: None,
                follow_redirects: ClientConfig::DEFAULT_FOLLOW_REDIRECTS,
                headers: Vec::new(),
                pool_size: ClientConfig::DEFAULT_POOL_SIZE,
            },
        }
    }

    /// Sets the request timeout. Must be greater than zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries.
    /// Must not exceed [`ClientConfig::MAX_RETRIES_LIMIT`].
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Sets whether HTTP redirects are followed automatically.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Appends a header sent with every request.
    ///
    /// Headers are kept in insertion order; adding the same name twice keeps both entries.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Appends several headers sent with every request, in iteration order.
    pub fn headers<I, N, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (N, V)>,
        N: Into<String>,
        V: Into<String>,
    {
        self.config
            .headers
            .extend(headers.into_iter().map(|(n, v)| (n.into(), v.into())));
        self
    }

    /// Sets the connection pool size. Must be at least 1.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if:
    ///
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries exceeds [`ClientConfig::MAX_RETRIES_LIMIT`], or
    /// - the pool size is zero.
    ///
    /// If several settings are invalid, the first one in the order above is reported.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let c = self.config;
        if !(c.base_url.starts_with("http://") || c.base_url.starts_with("https://")) {
            return Err(ConfigError::new(ErrorKind::InvalidBaseUrl {
                url: c.base_url,
            }));
        }
        if c.timeout.is_zero() {
            return Err(ConfigError::new(ErrorKind::ZeroTimeout));
        }
        if c.max_retries > ClientConfig::MAX_RETRIES_LIMIT {
            return Err(ConfigError::new(ErrorKind::TooManyRetries {
                requested: c.max_retries,
                max: ClientConfig::MAX_RETRIES_LIMIT,
            }));
        }
        if c.pool_size == 0 {
            return Err(ConfigError::new(ErrorKind::ZeroPoolSize));
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_types_are_send_sync() {
        fn assert_bounds<T: Send + Sync + 'static>() {}
        assert_bounds::<ClientConfig>();
        assert_bounds::<ClientConfigBuilder>();
    }
}
