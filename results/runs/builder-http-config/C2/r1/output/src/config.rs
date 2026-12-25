use std::time::Duration;

use crate::ConfigError;

/// The largest accepted value for [`ClientConfigBuilder::max_retries`].
pub(crate) const MAX_RETRIES_LIMIT: u32 = 10;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
const DEFAULT_FOLLOW_REDIRECTS: bool = true;
const DEFAULT_POOL_SIZE: usize = 10;

/// Describes how the HTTP client should connect.
///
/// A `ClientConfig` is always valid: every constructor checks its settings
/// and returns a [`ConfigError`] if any of them is invalid.
///
/// Create one with [`ClientConfig::new`] to use the defaults, or with
/// [`ClientConfig::builder`] to customize optional settings.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use httpconf::ClientConfig;
///
/// let config = ClientConfig::builder("https://api.example.com")
///     .timeout(Duration::from_secs(10))
///     .proxy("http://proxy.internal:3128")
///     .follow_redirects(false)
///     .build()?;
///
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
/// assert!(!config.follow_redirects());
/// # Ok::<(), httpconf::ConfigError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    /// Creates a config for `base_url` with every optional setting at its default.
    ///
    /// | Setting | Default |
    /// |---|---|
    /// | timeout | 30 seconds |
    /// | max retries | 3 |
    /// | user agent | `httpconf/0.1` |
    /// | proxy | none |
    /// | follow redirects | `true` |
    /// | default headers | none |
    /// | connection pool size | 10 |
    ///
    /// # Errors
    ///
    /// Returns an error if `base_url` does not start with `http://` or `https://`.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.base_url(), "https://api.example.com");
    ///
    /// assert!(ClientConfig::new("ftp://example.com").is_err());
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Returns a builder for a config with the given `base_url`.
    ///
    /// All optional settings start at their defaults (see [`ClientConfig::new`]).
    /// Settings are validated when [`ClientConfigBuilder::build`] is called.
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url.into())
    }

    /// Returns the base URL that requests are made relative to.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the request timeout. Always greater than zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the maximum number of times a failed request is retried. At most 10.
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the value sent in the `User-Agent` header.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Returns the proxy URL, if one is configured.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Returns whether HTTP redirects are followed.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the headers sent with every request, as `(name, value)` pairs,
    /// in the order they were added.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Returns the maximum number of pooled connections. Always greater than zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builds a [`ClientConfig`] with customized settings.
///
/// Created by [`ClientConfig::builder`]. Any setting that is not changed
/// keeps its default. Call [`build`](Self::build) to validate the settings
/// and obtain the config.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use httpconf::ClientConfig;
///
/// let config = ClientConfig::builder("https://api.example.com")
///     .max_retries(5)
///     .user_agent("my-service/2.0")
///     .header("Accept", "application/json")
///     .header("X-Tenant", "contoso")
///     .pool_size(32)
///     .build()?;
///
/// assert_eq!(config.headers().len(), 2);
/// # Ok::<(), httpconf::ConfigError>(())
/// ```
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    fn new(base_url: String) -> Self {
        Self {
            config: ClientConfig {
                base_url,
                timeout: DEFAULT_TIMEOUT,
                max_retries: DEFAULT_MAX_RETRIES,
                user_agent: DEFAULT_USER_AGENT.to_owned(),
                proxy: None,
                follow_redirects: DEFAULT_FOLLOW_REDIRECTS,
                headers: Vec::new(),
                pool_size: DEFAULT_POOL_SIZE,
            },
        }
    }

    /// Sets the request timeout. Must be greater than zero. Defaults to 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how many times a failed request is retried. Must be at most 10. Defaults to 3.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the value sent in the `User-Agent` header. Defaults to `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`. By default no proxy is used.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Sets whether HTTP redirects are followed. Defaults to `true`.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Adds a header sent with every request.
    ///
    /// Can be called repeatedly; headers are kept in the order they were added.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Adds several headers sent with every request, after any already added.
    pub fn headers<N, V>(mut self, headers: impl IntoIterator<Item = (N, V)>) -> Self
    where
        N: Into<String>,
        V: Into<String>,
    {
        self.config
            .headers
            .extend(headers.into_iter().map(|(n, v)| (n.into(), v.into())));
        self
    }

    /// Sets the maximum number of pooled connections. Must be greater than zero. Defaults to 10.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and creates the [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns an error if:
    ///
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries is greater than 10, or
    /// - the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        if !(config.base_url.starts_with("http://") || config.base_url.starts_with("https://")) {
            return Err(ConfigError::invalid_base_url(&config.base_url));
        }
        if config.timeout.is_zero() {
            return Err(ConfigError::zero_timeout());
        }
        if config.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::too_many_retries(config.max_retries));
        }
        if config.pool_size == 0 {
            return Err(ConfigError::zero_pool_size());
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ClientConfig>();
        assert_send_sync::<ClientConfigBuilder>();
        assert_send_sync::<ConfigError>();
    }
}
