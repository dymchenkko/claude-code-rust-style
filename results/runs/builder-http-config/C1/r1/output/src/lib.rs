//! Configuration for our HTTP client.
//!
//! A [`ClientConfig`] describes how the HTTP client connects. Create one with
//! defaults via [`ClientConfig::new`], or customize any combination of
//! optional settings via [`ClientConfig::builder`]:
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
//! assert_eq!(config.pool_size(), 10); // Unchanged default.
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! Validation happens when the config is created, so every `ClientConfig`
//! value is guaranteed to be valid.

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Default request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Default maximum number of retries.
pub const DEFAULT_MAX_RETRIES: u32 = 3;
/// Default `User-Agent` string.
pub const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
/// Default for whether redirects are followed.
pub const DEFAULT_FOLLOW_REDIRECTS: bool = true;
/// Default connection pool size.
pub const DEFAULT_POOL_SIZE: usize = 10;
/// Largest accepted value for [`ClientConfigBuilder::max_retries`].
pub const MAX_RETRIES_LIMIT: u32 = 10;

/// A validated HTTP client configuration.
///
/// Instances can only be obtained through [`ClientConfig::new`] or
/// [`ClientConfigBuilder::build`], both of which reject invalid settings, so a
/// `ClientConfig` is always valid.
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
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidBaseUrl`] if `base_url` does not start
    /// with `http://` or `https://`.
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Returns a builder for customizing a config for `base_url`.
    ///
    /// Settings that are not explicitly changed keep their defaults.
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url)
    }

    /// Returns the base URL that requests are resolved against.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the request timeout. Always greater than zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the maximum number of retries. At most [`MAX_RETRIES_LIMIT`].
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the `User-Agent` string sent with requests.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Returns the proxy URL, if one is configured.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Returns whether HTTP redirects are followed.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the default headers as `(name, value)` pairs, in the order
    /// they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Returns the connection pool size. Always greater than zero.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for a [`ClientConfig`].
///
/// Obtained from [`ClientConfig::builder`]. Each setter replaces the
/// corresponding setting; [`build`](Self::build) validates the result.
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

    /// Sets the request timeout. Must be greater than zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries. Must be at most
    /// [`MAX_RETRIES_LIMIT`].
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` string.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Sets the proxy URL.
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy.into());
        self
    }

    /// Sets whether HTTP redirects are followed.
    pub fn follow_redirects(mut self, follow_redirects: bool) -> Self {
        self.config.follow_redirects = follow_redirects;
        self
    }

    /// Appends a default header sent with every request.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Appends several default headers sent with every request.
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

    /// Sets the connection pool size. Must be greater than zero.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished config.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] describing the first invalid setting found.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        if !(config.base_url.starts_with("http://") || config.base_url.starts_with("https://")) {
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
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL does not start with `http://` or `https://`. Holds the
    /// rejected URL.
    InvalidBaseUrl(String),
    /// The timeout is zero.
    ZeroTimeout,
    /// The retry count exceeds [`MAX_RETRIES_LIMIT`]. Holds the rejected
    /// count.
    TooManyRetries(u32),
    /// The connection pool size is zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBaseUrl(url) => {
                write!(f, "base URL {url:?} must start with http:// or https://")
            }
            Self::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            Self::TooManyRetries(n) => {
                write!(
                    f,
                    "max retries is {n}, but must be at most {MAX_RETRIES_LIMIT}"
                )
            }
            Self::ZeroPoolSize => f.write_str("connection pool size must be greater than zero"),
        }
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_uses_defaults() {
        let config = ClientConfig::new("https://api.example.com").unwrap();

        assert_eq!(config.base_url(), "https://api.example.com");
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
        assert_eq!(
            ClientConfig::builder("http://localhost").build(),
            ClientConfig::new("http://localhost"),
        );
    }

    #[test]
    fn builder_customizes_every_setting() {
        let config = ClientConfig::builder("https://api.example.com/v2")
            .timeout(Duration::from_millis(1500))
            .max_retries(10)
            .user_agent("my-service/1.4")
            .proxy("http://proxy.internal:3128")
            .follow_redirects(false)
            .header("Accept", "application/json")
            .headers([("X-Team", "payments"), ("X-Trace", "on")])
            .pool_size(64)
            .build()
            .unwrap();

        assert_eq!(config.base_url(), "https://api.example.com/v2");
        assert_eq!(config.timeout(), Duration::from_millis(1500));
        assert_eq!(config.max_retries(), 10);
        assert_eq!(config.user_agent(), "my-service/1.4");
        assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
        assert!(!config.follow_redirects());
        assert_eq!(
            config.headers(),
            [
                ("Accept".to_owned(), "application/json".to_owned()),
                ("X-Team".to_owned(), "payments".to_owned()),
                ("X-Trace".to_owned(), "on".to_owned()),
            ],
        );
        assert_eq!(config.pool_size(), 64);
    }

    #[test]
    fn builder_customizes_some_settings_and_keeps_other_defaults() {
        let config = ClientConfig::builder("http://localhost:8080")
            .max_retries(0)
            .follow_redirects(false)
            .build()
            .unwrap();

        assert_eq!(config.max_retries(), 0);
        assert!(!config.follow_redirects());
        assert_eq!(config.timeout(), DEFAULT_TIMEOUT);
        assert_eq!(config.user_agent(), DEFAULT_USER_AGENT);
        assert_eq!(config.proxy(), None);
        assert!(config.headers().is_empty());
        assert_eq!(config.pool_size(), DEFAULT_POOL_SIZE);
    }

    #[test]
    fn rejects_base_url_without_http_scheme() {
        for url in ["", "example.com", "ftp://example.com", "HTTP://example.com"] {
            assert_eq!(
                ClientConfig::new(url),
                Err(ConfigError::InvalidBaseUrl(url.to_owned())),
                "url: {url:?}",
            );
        }
    }

    #[test]
    fn rejects_zero_timeout() {
        let result = ClientConfig::builder("https://example.com")
            .timeout(Duration::ZERO)
            .build();
        assert_eq!(result, Err(ConfigError::ZeroTimeout));
    }

    #[test]
    fn rejects_more_than_ten_retries() {
        let result = ClientConfig::builder("https://example.com")
            .max_retries(11)
            .build();
        assert_eq!(result, Err(ConfigError::TooManyRetries(11)));
    }

    #[test]
    fn rejects_zero_pool_size() {
        let result = ClientConfig::builder("https://example.com")
            .pool_size(0)
            .build();
        assert_eq!(result, Err(ConfigError::ZeroPoolSize));
    }

    #[test]
    fn error_messages_are_descriptive() {
        assert_eq!(
            ConfigError::TooManyRetries(11).to_string(),
            "max retries is 11, but must be at most 10",
        );
        assert_eq!(
            ConfigError::InvalidBaseUrl("ftp://x".to_owned()).to_string(),
            "base URL \"ftp://x\" must start with http:// or https://",
        );
    }

    #[test]
    fn config_error_is_std_error() {
        fn assert_error<E: Error + Send + Sync + 'static>() {}
        assert_error::<ConfigError>();
    }
}
