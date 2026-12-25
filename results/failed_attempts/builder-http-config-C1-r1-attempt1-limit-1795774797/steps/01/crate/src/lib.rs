//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`]. A config with every optional setting
//! at its default is created with [`ClientConfig::new`]; customized configs
//! are created with [`ClientConfig::builder`]:
//!
//! ```
//! use std::time::Duration;
//!
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(5)
//!     .header("Accept", "application/json")
//!     .build()?;
//!
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! assert_eq!(config.max_retries(), 5);
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! Every [`ClientConfig`] is valid: invalid settings are rejected with a
//! [`ConfigError`] when the config is created.

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Default request timeout.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Default number of retries for a failed request.
const DEFAULT_MAX_RETRIES: u32 = 3;

/// Largest accepted value for [`ClientConfigBuilder::max_retries`].
const MAX_RETRIES_LIMIT: u32 = 10;

/// Default `User-Agent` header value.
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";

/// Default for [`ClientConfigBuilder::follow_redirects`].
const DEFAULT_FOLLOW_REDIRECTS: bool = true;

/// Default connection pool size.
const DEFAULT_POOL_SIZE: usize = 10;

/// URL schemes accepted for the base URL.
const ALLOWED_SCHEMES: [&str; 2] = ["http://", "https://"];

/// Describes how the HTTP client connects.
///
/// A `ClientConfig` is always valid; it can only be obtained through
/// [`ClientConfig::new`] or [`ClientConfigBuilder::build`], both of which
/// validate their input.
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
    /// Creates a config for `base_url` with every optional setting at its
    /// default.
    ///
    /// | Setting              | Default        |
    /// |----------------------|----------------|
    /// | timeout              | 30 seconds     |
    /// | max retries          | 3              |
    /// | user agent           | `httpconf/0.1` |
    /// | proxy                | none           |
    /// | follow redirects     | `true`         |
    /// | default headers      | empty          |
    /// | connection pool size | 10             |
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidBaseUrl`] if `base_url` does not start
    /// with `http://` or `https://`.
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.max_retries(), 3);
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Returns a builder for a config with `base_url`, with every optional
    /// setting initially at its default.
    ///
    /// Validation happens in [`ClientConfigBuilder::build`].
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// let config = ClientConfig::builder("https://api.example.com")
    ///     .follow_redirects(false)
    ///     .build()?;
    /// assert!(!config.follow_redirects());
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url)
    }

    /// Returns the base URL that requests are made relative to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the request timeout. Never zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the maximum number of retries for a failed request. At most
    /// 10.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the `User-Agent` header value.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Returns the proxy URL, if one is configured.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Returns whether the client follows HTTP redirects.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the headers sent with every request, as `(name, value)` pairs
    /// in the order they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Returns the connection pool size. Never zero.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builds a [`ClientConfig`] with any combination of optional settings
/// changed.
///
/// Created with [`ClientConfig::builder`]. Settings that are not set keep
/// their defaults (see [`ClientConfig::new`]). Setters may be called in any
/// order; calling a setter twice keeps the last value, except for
/// [`header`](Self::header), which accumulates.
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    fn new(base_url: impl Into<String>) -> Self {
        Self {
            config: ClientConfig {
                base_url: base_url.into(),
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

    /// Sets the request timeout. Must be non-zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries for a failed request. Must be at
    /// most 10.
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

    /// Sets whether the client follows HTTP redirects.
    pub fn follow_redirects(mut self, follow_redirects: bool) -> Self {
        self.config.follow_redirects = follow_redirects;
        self
    }

    /// Adds a header sent with every request.
    ///
    /// Headers are kept in the order they are added. Adding a header whose
    /// name is already present does not replace the earlier one.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the connection pool size. Must be non-zero.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished config.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] describing the first invalid setting found:
    ///
    /// - [`ConfigError::InvalidBaseUrl`] if the base URL does not start with
    ///   `http://` or `https://`.
    /// - [`ConfigError::ZeroTimeout`] if the timeout is zero.
    /// - [`ConfigError::TooManyRetries`] if max retries is greater than 10.
    /// - [`ConfigError::ZeroPoolSize`] if the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        if !ALLOWED_SCHEMES
            .iter()
            .any(|scheme| config.base_url.starts_with(scheme))
        {
            return Err(ConfigError::InvalidBaseUrl(config.base_url));
        }
        if config.timeout.is_zero() {
            return Err(ConfigError::ZeroTimeout);
        }
        if config.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::TooManyRetries(config.max_retries));
        }
        if config.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(config)
    }
}

/// The reason a [`ClientConfig`] could not be created.
///
/// New variants may be added in future releases.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL does not start with `http://` or `https://`. Holds the
    /// rejected URL.
    InvalidBaseUrl(String),
    /// The timeout is zero.
    ZeroTimeout,
    /// More than 10 retries were requested. Holds the requested count.
    TooManyRetries(u32),
    /// The connection pool size is zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBaseUrl(url) => write!(
                f,
                "base URL {url:?} must start with \"http://\" or \"https://\""
            ),
            Self::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            Self::TooManyRetries(n) => write!(
                f,
                "max retries must be at most {MAX_RETRIES_LIMIT}, got {n}"
            ),
            Self::ZeroPoolSize => f.write_str("connection pool size must be greater than zero"),
        }
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://api.example.com";

    #[test]
    fn new_uses_defaults() {
        let config = ClientConfig::new(URL).unwrap();

        assert_eq!(config.base_url(), URL);
        assert_eq!(config.timeout(), Duration::from_secs(30));
        assert_eq!(config.max_retries(), 3);
        assert_eq!(config.user_agent(), "httpconf/0.1");
        assert_eq!(config.proxy(), None);
        assert!(config.follow_redirects());
        assert!(config.headers().is_empty());
        assert_eq!(config.pool_size(), 10);
    }

    #[test]
    fn builder_without_changes_equals_new() {
        assert_eq!(ClientConfig::builder(URL).build(), ClientConfig::new(URL));
    }

    #[test]
    fn accepts_http_and_https() {
        assert!(ClientConfig::new("http://localhost:8080").is_ok());
        assert!(ClientConfig::new("https://example.com/api").is_ok());
    }

    #[test]
    fn rejects_base_url_without_http_scheme() {
        for url in [
            "",
            "example.com",
            "ftp://example.com",
            "http:/x",
            " https://x",
        ] {
            assert_eq!(
                ClientConfig::new(url),
                Err(ConfigError::InvalidBaseUrl(url.to_owned())),
                "url: {url:?}"
            );
        }
    }

    #[test]
    fn rejects_zero_timeout() {
        let result = ClientConfig::builder(URL).timeout(Duration::ZERO).build();
        assert_eq!(result, Err(ConfigError::ZeroTimeout));
    }

    #[test]
    fn accepts_tiny_timeout() {
        let config = ClientConfig::builder(URL)
            .timeout(Duration::from_nanos(1))
            .build()
            .unwrap();
        assert_eq!(config.timeout(), Duration::from_nanos(1));
    }

    #[test]
    fn retry_limit_is_inclusive() {
        let config = ClientConfig::builder(URL).max_retries(10).build().unwrap();
        assert_eq!(config.max_retries(), 10);
        assert_eq!(
            ClientConfig::builder(URL).max_retries(11).build(),
            Err(ConfigError::TooManyRetries(11))
        );
    }

    #[test]
    fn accepts_zero_retries() {
        let config = ClientConfig::builder(URL).max_retries(0).build().unwrap();
        assert_eq!(config.max_retries(), 0);
    }

    #[test]
    fn rejects_zero_pool_size() {
        let result = ClientConfig::builder(URL).pool_size(0).build();
        assert_eq!(result, Err(ConfigError::ZeroPoolSize));
    }

    #[test]
    fn last_setter_call_wins() {
        let config = ClientConfig::builder(URL)
            .max_retries(11)
            .max_retries(2)
            .build()
            .unwrap();
        assert_eq!(config.max_retries(), 2);
    }

    #[test]
    fn headers_accumulate_in_order() {
        let config = ClientConfig::builder(URL)
            .header("X-A", "1")
            .header("X-B", "2")
            .header("X-A", "3")
            .build()
            .unwrap();
        assert_eq!(
            config.headers(),
            [
                ("X-A".to_owned(), "1".to_owned()),
                ("X-B".to_owned(), "2".to_owned()),
                ("X-A".to_owned(), "3".to_owned()),
            ]
        );
    }

    #[test]
    fn errors_have_messages() {
        let errors = [
            ConfigError::InvalidBaseUrl("x".to_owned()),
            ConfigError::ZeroTimeout,
            ConfigError::TooManyRetries(11),
            ConfigError::ZeroPoolSize,
        ];
        for error in errors {
            assert!(!error.to_string().is_empty());
        }
        assert_eq!(
            ConfigError::TooManyRetries(11).to_string(),
            "max retries must be at most 10, got 11"
        );
    }
}
