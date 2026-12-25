use std::time::Duration;

use crate::error::{ConfigError, ErrorKind};

/// Default request timeout.
///
/// Long enough for slow but healthy upstreams; short enough that a hung
/// connection does not block a caller indefinitely.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Default number of retries after the initial attempt.
const DEFAULT_MAX_RETRIES: u32 = 3;

/// Upper bound for [`ClientConfigBuilder::max_retries`].
///
/// Retrying more often than this mostly amplifies load on an already
/// struggling upstream. Raising it is a public API change, as configs that are
/// currently rejected would start to be accepted.
const MAX_RETRIES_LIMIT: u32 = 10;

/// Default `User-Agent`, identifying this crate and its major/minor version.
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";

/// Default number of pooled connections.
const DEFAULT_POOL_SIZE: usize = 10;

/// URL schemes accepted for the base URL.
const ALLOWED_SCHEMES: [&str; 2] = ["http://", "https://"];

/// Describes how the HTTP client connects; always valid once created.
///
/// Create one with [`ClientConfig::new`] to use all defaults, or with
/// [`ClientConfig::builder`] to customize optional settings. See the
/// [crate documentation](crate) for the list of defaults and constraints.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use httpconf::ClientConfig;
///
/// let config = ClientConfig::builder("https://api.example.com")
///     .timeout(Duration::from_secs(10))
///     .follow_redirects(false)
///     .build()?;
///
/// assert_eq!(config.base_url(), "https://api.example.com");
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
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::new("http://localhost:8080")?;
    /// assert_eq!(config.pool_size(), 10);
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if `base_url` does not start with `http://` or `https://`.
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url` with customized optional settings.
    ///
    /// Nothing is validated until [`ClientConfigBuilder::build`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::builder("https://api.example.com")
    ///     .user_agent("billing-service/2.4")
    ///     .pool_size(32)
    ///     .build()?;
    ///
    /// assert_eq!(config.user_agent(), "billing-service/2.4");
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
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

    /// Returns the request timeout; never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns how often a failed request is retried; at most 10.
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the value sent in the `User-Agent` header.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Returns the proxy URL, or `None` if connecting directly.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Returns whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the headers sent with every request as `(name, value)` pairs.
    ///
    /// Headers are yielded in the order they were added. Duplicate names are
    /// preserved, as HTTP permits repeated headers.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::builder("https://api.example.com")
    ///     .header("Accept", "application/json")
    ///     .build()?;
    ///
    /// let headers: Vec<_> = config.headers().collect();
    /// assert_eq!(headers, [("Accept", "application/json")]);
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    #[must_use]
    pub fn headers(&self) -> impl ExactSizeIterator<Item = (&str, &str)> + '_ {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Returns the maximum number of pooled connections; never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for a [`ClientConfig`] with customized optional settings.
///
/// Created by [`ClientConfig::builder`]. Settings that are not changed keep
/// their defaults. Validation happens in [`build`](Self::build).
#[derive(Debug, Clone)]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the request timeout; must be non-zero.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how often a failed request is retried; must be at most 10.
    #[must_use]
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the value sent in the `User-Agent` header.
    #[must_use]
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes all connections through the proxy at `proxy`.
    #[must_use]
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy.into());
        self
    }

    /// Sets whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Adds a header sent with every request.
    ///
    /// Can be called repeatedly; headers are kept in insertion order and
    /// existing headers with the same name are not replaced.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the maximum number of pooled connections; must be non-zero.
    #[must_use]
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and creates the [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns an error if
    ///
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries is greater than 10, or
    /// - the pool size is zero.
    ///
    /// If several settings are invalid, the first one in the order above is
    /// reported.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        if !ALLOWED_SCHEMES
            .iter()
            .any(|scheme| config.base_url.starts_with(scheme))
        {
            return Err(ConfigError::new(ErrorKind::BaseUrl(config.base_url)));
        }
        if config.timeout.is_zero() {
            return Err(ConfigError::new(ErrorKind::Timeout(config.timeout)));
        }
        if config.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::new(ErrorKind::MaxRetries {
                value: config.max_retries,
                limit: MAX_RETRIES_LIMIT,
            }));
        }
        if config.pool_size == 0 {
            return Err(ConfigError::new(ErrorKind::PoolSize));
        }
        Ok(config)
    }
}
