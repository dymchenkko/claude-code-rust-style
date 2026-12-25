use std::time::Duration;

use crate::error::{ConfigError, ErrorKind};

/// Timeout used when none is configured.
///
/// Long enough for typical API calls over slow links, short enough that a hung
/// server is noticed within a reasonable time.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Number of retries used when none is configured.
const DEFAULT_MAX_RETRIES: u32 = 3;

/// Upper bound on retries.
///
/// Prevents a misconfigured client from hammering a failing server. Changing
/// this alters which configs are accepted, so treat it as part of the API.
pub(crate) const MAX_RETRIES_LIMIT: u32 = 10;

/// User agent used when none is configured; tracks the crate's major.minor version.
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";

/// Connection pool size used when none is configured.
const DEFAULT_POOL_SIZE: usize = 10;

/// Validated settings describing how the HTTP client connects.
///
/// A `ClientConfig` can only be obtained through [`ClientConfig::new`] or
/// [`ClientConfigBuilder::build`], both of which validate every setting, so an
/// existing value is always valid. See the [crate docs](crate) for defaults.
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
///     .proxy("http://proxy.internal:3128")
///     .build()?;
///
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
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
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::new("https://api.example.com").unwrap();
    /// assert!(config.follow_redirects());
    /// assert!(ClientConfig::new("ftp://example.com").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if `base_url` does not start with `http://` or `https://`.
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url` with optional settings at their defaults.
    ///
    /// Nothing is validated until [`ClientConfigBuilder::build`] is called.
    #[must_use]
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder {
            config: Self {
                base_url: base_url.into(),
                timeout: DEFAULT_TIMEOUT,
                max_retries: DEFAULT_MAX_RETRIES,
                user_agent: DEFAULT_USER_AGENT.to_owned(),
                proxy: None,
                follow_redirects: true,
                headers: Vec::new(),
                pool_size: DEFAULT_POOL_SIZE,
            },
        }
    }

    /// Returns the base URL requests are resolved against.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the per-request timeout; never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns how often a failed request is retried; at most 10.
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the `User-Agent` header value sent with each request.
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

    /// Returns the default headers as `(name, value)` pairs, in insertion order.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::builder("https://api.example.com")
    ///     .header("Accept", "application/json")
    ///     .build()
    ///     .unwrap();
    ///
    /// let headers: Vec<_> = config.headers().collect();
    /// assert_eq!(headers, [("Accept", "application/json")]);
    /// ```
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> + Clone {
        self.headers.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Returns the maximum number of pooled connections; never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for a [`ClientConfig`] with any combination of optional settings.
///
/// Created by [`ClientConfig::builder`]. Setters never fail; all validation
/// happens in [`build`](Self::build).
#[derive(Debug, Clone)]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the per-request timeout. Must be non-zero. Default: 30 seconds.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how often a failed request is retried. Must be at most 10. Default: 3.
    #[must_use]
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value. Default: `httpconf/0.1`.
    #[must_use]
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy`. Default: no proxy.
    #[must_use]
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy.into());
        self
    }

    /// Sets whether HTTP redirects are followed automatically. Default: `true`.
    #[must_use]
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Appends a default header sent with every request.
    ///
    /// Headers keep insertion order; adding the same name twice keeps both entries.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Appends several default headers, as by repeated calls to [`header`](Self::header).
    #[must_use]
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

    /// Sets the maximum number of pooled connections. Must be non-zero. Default: 10.
    #[must_use]
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates all settings and returns the finished config.
    ///
    /// # Errors
    ///
    /// Returns an error if any of the following holds; the first one found is reported:
    ///
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries exceeds 10,
    /// - the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let c = &self.config;
        let kind = if !(c.base_url.starts_with("http://") || c.base_url.starts_with("https://")) {
            Some(ErrorKind::InvalidBaseUrl)
        } else if c.timeout.is_zero() {
            Some(ErrorKind::ZeroTimeout)
        } else if c.max_retries > MAX_RETRIES_LIMIT {
            Some(ErrorKind::TooManyRetries(c.max_retries))
        } else if c.pool_size == 0 {
            Some(ErrorKind::ZeroPoolSize)
        } else {
            None
        };
        match kind {
            Some(kind) => Err(ConfigError::new(kind)),
            None => Ok(self.config),
        }
    }
}
