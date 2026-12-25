//! Configuration for our HTTP client.
//!
//! A [`ClientConfig`] describes how the HTTP client should connect. Create one
//! with every optional setting at its default using [`ClientConfig::new`], or
//! customize any combination of settings with [`ClientConfig::builder`]:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! # fn main() -> Result<(), httpconf::ConfigError> {
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(5)
//!     .header("Accept", "application/json")
//!     .build()?;
//!
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! assert_eq!(config.user_agent(), "httpconf/0.1"); // untouched settings keep their defaults
//! # Ok(())
//! # }
//! ```
//!
//! Validation happens when the config is created, so a `ClientConfig` value is
//! always valid.

use std::error::Error;
use std::fmt;
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
const DEFAULT_FOLLOW_REDIRECTS: bool = true;
const DEFAULT_POOL_SIZE: usize = 10;
const RETRY_LIMIT: u32 = 10;

/// Validated configuration for the HTTP client.
///
/// A `ClientConfig` can only be obtained through [`ClientConfig::new`] or
/// [`ClientConfigBuilder::build`], both of which validate their input, so every
/// `ClientConfig` is guaranteed to be valid.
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
    /// | Setting | Default |
    /// |---|---|
    /// | timeout | 30 seconds |
    /// | max retries | 3 |
    /// | user agent | `httpconf/0.1` |
    /// | proxy | none |
    /// | follow redirects | `true` |
    /// | default headers | empty |
    /// | connection pool size | 10 |
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidBaseUrl`] if `base_url` does not start
    /// with `http://` or `https://`.
    ///
    /// ```
    /// let config = httpconf::ClientConfig::new("https://api.example.com").unwrap();
    /// assert_eq!(config.max_retries(), 3);
    ///
    /// assert!(httpconf::ClientConfig::new("ftp://example.com").is_err());
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url`.
    ///
    /// Every optional setting starts at its default (see [`ClientConfig::new`]);
    /// call the builder's methods to change any of them, then
    /// [`build`](ClientConfigBuilder::build) to validate and finish.
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder {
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

    /// The base URL every request is resolved against.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// How long a request may take before it is abandoned. Never zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// How many times a failed request is retried. At most 10.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// The `User-Agent` sent with each request.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The proxy URL requests are routed through, if any.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether HTTP redirects are followed automatically.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers sent with every request, as `(name, value)` pairs in the order
    /// they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The maximum number of pooled connections. Never zero.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if !(self.base_url.starts_with("http://") || self.base_url.starts_with("https://")) {
            return Err(ConfigError::InvalidBaseUrl(self.base_url.clone()));
        }
        if self.timeout.is_zero() {
            return Err(ConfigError::ZeroTimeout);
        }
        if self.max_retries > RETRY_LIMIT {
            return Err(ConfigError::TooManyRetries(self.max_retries));
        }
        if self.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(())
    }
}

/// Builder for a [`ClientConfig`], created by [`ClientConfig::builder`].
///
/// Setters can be called in any order and any number of times; the last call
/// wins (except [`header`](Self::header), which appends). Nothing is validated
/// until [`build`](Self::build).
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `build` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the request timeout. Must be non-zero. Default: 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how many times a failed request is retried. Must be at most 10.
    /// Default: 3.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value. Default: `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the given proxy URL. Default: no proxy.
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy.into());
        self
    }

    /// Removes any proxy previously set with [`proxy`](Self::proxy).
    pub fn no_proxy(mut self) -> Self {
        self.config.proxy = None;
        self
    }

    /// Sets whether redirects are followed automatically. Default: `true`.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Appends a header sent with every request. Default: no headers.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the maximum number of pooled connections. Must be non-zero.
    /// Default: 10.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished config.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the base URL does not start with `http://`
    /// or `https://`, the timeout is zero, max retries exceeds 10, or the pool
    /// size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        self.config.validate()?;
        Ok(self.config)
    }
}

/// Why a [`ClientConfig`] could not be created.
///
/// New variants may be added in future releases.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL does not start with `http://` or `https://`. Holds the
    /// rejected URL.
    InvalidBaseUrl(String),
    /// The timeout was zero.
    ZeroTimeout,
    /// More than 10 retries were requested. Holds the requested count.
    TooManyRetries(u32),
    /// The connection pool size was zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::InvalidBaseUrl(url) => {
                write!(f, "base URL {url:?} must start with http:// or https://")
            }
            ConfigError::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            ConfigError::TooManyRetries(n) => {
                write!(f, "max retries must be at most {RETRY_LIMIT}, got {n}")
            }
            ConfigError::ZeroPoolSize => {
                f.write_str("connection pool size must be greater than zero")
            }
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
    fn builder_with_no_changes_matches_new() {
        assert_eq!(ClientConfig::builder(URL).build(), ClientConfig::new(URL));
    }

    #[test]
    fn customize_every_setting() {
        let config = ClientConfig::builder("http://internal.local:8080")
            .timeout(Duration::from_millis(1500))
            .max_retries(10)
            .user_agent("billing-service/2.3")
            .proxy("http://proxy.local:3128")
            .follow_redirects(false)
            .header("Accept", "application/json")
            .header("X-Team", "billing")
            .pool_size(64)
            .build()
            .unwrap();

        assert_eq!(config.base_url(), "http://internal.local:8080");
        assert_eq!(config.timeout(), Duration::from_millis(1500));
        assert_eq!(config.max_retries(), 10);
        assert_eq!(config.user_agent(), "billing-service/2.3");
        assert_eq!(config.proxy(), Some("http://proxy.local:3128"));
        assert!(!config.follow_redirects());
        assert_eq!(
            config.headers(),
            [
                ("Accept".to_owned(), "application/json".to_owned()),
                ("X-Team".to_owned(), "billing".to_owned()),
            ]
        );
        assert_eq!(config.pool_size(), 64);
    }

    #[test]
    fn customize_a_few_settings_keeps_other_defaults() {
        let config = ClientConfig::builder(URL)
            .pool_size(2)
            .follow_redirects(false)
            .build()
            .unwrap();

        assert_eq!(config.pool_size(), 2);
        assert!(!config.follow_redirects());
        assert_eq!(config.timeout(), Duration::from_secs(30));
        assert_eq!(config.max_retries(), 3);
        assert_eq!(config.user_agent(), "httpconf/0.1");
        assert_eq!(config.proxy(), None);
        assert!(config.headers().is_empty());
    }

    #[test]
    fn later_setter_calls_win() {
        let config = ClientConfig::builder(URL)
            .max_retries(1)
            .max_retries(7)
            .proxy("http://proxy.local")
            .no_proxy()
            .build()
            .unwrap();
        assert_eq!(config.max_retries(), 7);
        assert_eq!(config.proxy(), None);
    }

    #[test]
    fn rejects_bad_base_url() {
        for url in ["", "example.com", "ftp://example.com", "HTTP//x"] {
            assert_eq!(
                ClientConfig::new(url),
                Err(ConfigError::InvalidBaseUrl(url.to_owned())),
                "{url:?}"
            );
        }
        assert!(ClientConfig::new("http://example.com").is_ok());
    }

    #[test]
    fn rejects_zero_timeout() {
        let err = ClientConfig::builder(URL).timeout(Duration::ZERO).build();
        assert_eq!(err, Err(ConfigError::ZeroTimeout));
    }

    #[test]
    fn rejects_more_than_ten_retries() {
        assert!(ClientConfig::builder(URL).max_retries(10).build().is_ok());
        let err = ClientConfig::builder(URL).max_retries(11).build();
        assert_eq!(err, Err(ConfigError::TooManyRetries(11)));
    }

    #[test]
    fn rejects_zero_pool_size() {
        let err = ClientConfig::builder(URL).pool_size(0).build();
        assert_eq!(err, Err(ConfigError::ZeroPoolSize));
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = ClientConfig::builder(URL)
            .max_retries(42)
            .build()
            .unwrap_err();
        assert_eq!(err.to_string(), "max retries must be at most 10, got 42");
        let _: &dyn Error = &err;
    }
}
