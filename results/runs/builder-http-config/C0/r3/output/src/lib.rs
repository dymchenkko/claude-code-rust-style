//! Configuration for our HTTP client.
//!
//! A [`ClientConfig`] describes how the HTTP client should connect. Every
//! `ClientConfig` that exists has passed validation, so code that receives
//! one never needs to re-check it.
//!
//! Use [`ClientConfig::new`] when the defaults are fine, or
//! [`ClientConfig::builder`] to change any combination of optional settings:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(5)
//!     .header("Accept", "application/json")
//!     .build()?;
//!
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! assert_eq!(config.pool_size(), 10); // untouched settings keep their defaults
//! # Ok::<(), httpconf::ConfigError>(())
//! ```

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Default request timeout: 30 seconds.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Default number of retries: 3.
pub const DEFAULT_MAX_RETRIES: u32 = 3;
/// Largest accepted value for [`ClientConfigBuilder::max_retries`].
pub const MAX_RETRIES_LIMIT: u32 = 10;
/// Default `User-Agent`: `httpconf/0.1`.
pub const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
/// Default for following redirects: `true`.
pub const DEFAULT_FOLLOW_REDIRECTS: bool = true;
/// Default connection pool size: 10.
pub const DEFAULT_POOL_SIZE: usize = 10;

/// A validated HTTP client configuration.
///
/// Create one with [`ClientConfig::new`] (all defaults) or
/// [`ClientConfig::builder`] (customized). A `ClientConfig` cannot be
/// modified after it is built, so it is always valid.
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
    ///
    /// ```
    /// let config = httpconf::ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.max_retries(), 3);
    /// # Ok::<(), httpconf::ConfigError>(())
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url`. Call setters for the
    /// settings you want to change, then [`ClientConfigBuilder::build`].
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

    /// Returns a builder pre-filled with this config's settings, for
    /// deriving a modified copy.
    pub fn to_builder(&self) -> ClientConfigBuilder {
        ClientConfigBuilder {
            config: self.clone(),
        }
    }

    /// The base URL; always starts with `http://` or `https://`.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The request timeout; never zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// The maximum number of retries; at most [`MAX_RETRIES_LIMIT`].
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// The `User-Agent` header value.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The proxy URL, if one is configured.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether the client follows redirects.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers sent with every request, as `(name, value)` pairs in the
    /// order they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The connection pool size; never zero.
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
        if self.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::TooManyRetries(self.max_retries));
        }
        if self.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(())
    }
}

/// Builder for a customized [`ClientConfig`].
///
/// Created by [`ClientConfig::builder`]. Settings you don't set keep their
/// defaults. Values are checked by [`build`](Self::build).
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `.build()` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the request timeout (default 30 seconds). Must be non-zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries (default 3). Must be at most
    /// [`MAX_RETRIES_LIMIT`].
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value (default `httpconf/0.1`).
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url` (default: no proxy).
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Removes any configured proxy.
    pub fn no_proxy(mut self) -> Self {
        self.config.proxy = None;
        self
    }

    /// Sets whether the client follows redirects (default `true`).
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Adds a header sent with every request. Can be called repeatedly;
    /// headers keep the order they were added in.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Removes all headers added so far.
    pub fn clear_headers(mut self) -> Self {
        self.config.headers.clear();
        self
    }

    /// Sets the connection pool size (default 10). Must be non-zero.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and produces the config.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] describing the first invalid setting found.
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
    /// More than [`MAX_RETRIES_LIMIT`] retries were requested. Holds the
    /// rejected value.
    TooManyRetries(u32),
    /// The connection pool size was zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::InvalidBaseUrl(url) => write!(
                f,
                "invalid base URL {url:?}: must start with http:// or https://"
            ),
            ConfigError::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            ConfigError::TooManyRetries(n) => {
                write!(
                    f,
                    "max retries must be at most {MAX_RETRIES_LIMIT}, got {n}"
                )
            }
            ConfigError::ZeroPoolSize => {
                f.write_str("connection pool size must be greater than zero")
            }
        }
    }
}

impl Error for ConfigError {}
