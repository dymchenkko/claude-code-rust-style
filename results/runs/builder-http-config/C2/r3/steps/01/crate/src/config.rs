use std::time::Duration;

use crate::error::{ConfigError, ErrorKind};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
const DEFAULT_FOLLOW_REDIRECTS: bool = true;
const DEFAULT_POOL_SIZE: usize = 10;

/// Largest accepted value for [`ClientConfigBuilder::max_retries`].
const MAX_RETRIES_LIMIT: u32 = 10;

/// A validated description of how the HTTP client should connect.
///
/// A `ClientConfig` is always valid: it can only be created through
/// [`ClientConfig::new`] or [`ClientConfigBuilder::build`], both of which
/// reject invalid settings.
///
/// | Setting | Default |
/// |---|---|
/// | [`timeout`](Self::timeout) | 30 seconds |
/// | [`max_retries`](Self::max_retries) | 3 |
/// | [`user_agent`](Self::user_agent) | `httpconf/0.1` |
/// | [`proxy`](Self::proxy) | none |
/// | [`follow_redirects`](Self::follow_redirects) | `true` |
/// | [`headers`](Self::headers) | empty |
/// | [`pool_size`](Self::pool_size) | 10 |
///
/// # Examples
///
/// ```
/// use httpconf::ClientConfig;
///
/// # fn main() -> Result<(), httpconf::ConfigError> {
/// let config = ClientConfig::builder("https://api.example.com")
///     .proxy("http://proxy.internal:8080")
///     .follow_redirects(false)
///     .build()?;
///
/// assert_eq!(config.proxy(), Some("http://proxy.internal:8080"));
/// assert!(!config.follow_redirects());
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
    /// Creates a config for `base_url` with every optional setting at its default.
    ///
    /// # Errors
    ///
    /// Returns an error if `base_url` does not start with `http://` or `https://`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use httpconf::ClientConfig;
    ///
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.timeout(), Duration::from_secs(30));
    /// # Ok(())
    /// # }
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url`, allowing optional settings to be changed.
    ///
    /// Validation happens in [`ClientConfigBuilder::build`].
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url.into())
    }

    /// Returns the base URL all requests are resolved against.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the per-request timeout. Never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the maximum number of retries for a failed request. At most 10.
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

    /// Returns whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the headers sent with every request, as `(name, value)` pairs in insertion order.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Returns the maximum number of pooled connections. Never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for [`ClientConfig`], created by [`ClientConfig::builder`].
///
/// Each setter replaces the corresponding default; settings that are not set
/// keep their default. Call [`build`](Self::build) to validate and obtain the
/// finished [`ClientConfig`].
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

    /// Sets the per-request timeout. Must be non-zero. Default: 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries. Must be at most 10. Default: 3.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value. Default: `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`. Default: no proxy.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Sets whether redirects are followed automatically. Default: `true`.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Appends a header sent with every request. Default: no headers.
    ///
    /// Headers are kept in insertion order; adding the same name twice keeps both entries.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Appends several headers sent with every request.
    ///
    /// Equivalent to calling [`header`](Self::header) for each pair.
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

    /// Sets the maximum number of pooled connections. Must be non-zero. Default: 10.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns an error if any setting is invalid:
    ///
    /// - the base URL does not start with `http://` or `https://`
    ///   ([`ConfigError::is_invalid_base_url`]),
    /// - the timeout is zero ([`ConfigError::is_zero_timeout`]),
    /// - more than 10 retries are requested ([`ConfigError::is_too_many_retries`]),
    /// - the pool size is zero ([`ConfigError::is_zero_pool_size`]).
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let c = &self.config;
        if !(c.base_url.starts_with("http://") || c.base_url.starts_with("https://")) {
            return Err(ConfigError::new(ErrorKind::InvalidBaseUrl(
                c.base_url.clone(),
            )));
        }
        if c.timeout.is_zero() {
            return Err(ConfigError::new(ErrorKind::ZeroTimeout));
        }
        if c.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::new(ErrorKind::TooManyRetries(c.max_retries)));
        }
        if c.pool_size == 0 {
            return Err(ConfigError::new(ErrorKind::ZeroPoolSize));
        }
        Ok(self.config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_boundary() {
        let ok = ClientConfig::builder("http://x")
            .max_retries(MAX_RETRIES_LIMIT)
            .build();
        assert!(ok.is_ok());
        let err = ClientConfig::builder("http://x")
            .max_retries(MAX_RETRIES_LIMIT + 1)
            .build()
            .unwrap_err();
        assert!(err.is_too_many_retries());
    }
}
