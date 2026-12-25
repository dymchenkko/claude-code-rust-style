//! Configuration for our HTTP client.
//!
//! A [`ClientConfig`] describes how the HTTP client should connect. Every
//! `ClientConfig` that exists has passed validation, so code that receives one
//! never needs to re-check it.
//!
//! # Examples
//!
//! A config with all defaults:
//!
//! ```
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(config.max_retries(), 3);
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! A customized config, via the builder:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(0)
//!     .header("Accept", "application/json")
//!     .build()?;
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! # Ok::<(), httpconf::ConfigError>(())
//! ```

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Default request timeout: 30 seconds.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Default number of retries.
pub const DEFAULT_MAX_RETRIES: u32 = 3;
/// Largest accepted value for [`ClientConfigBuilder::max_retries`].
pub const MAX_RETRIES_LIMIT: u32 = 10;
/// Default `User-Agent` value.
pub const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
/// Default connection pool size.
pub const DEFAULT_POOL_SIZE: usize = 10;

/// Validated configuration for the HTTP client.
///
/// Create one with [`ClientConfig::new`] (all defaults) or
/// [`ClientConfig::builder`] (any combination of settings changed).
/// Construction fails with a [`ConfigError`] if any setting is invalid, so a
/// `ClientConfig` value is always valid.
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

    /// Starts building a config for `base_url`. Settings not changed on the
    /// builder keep their defaults. Validation happens in
    /// [`ClientConfigBuilder::build`].
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url)
    }

    /// The base URL every request is resolved against.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Per-request timeout. Never zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// How many times a failed request is retried. At most
    /// [`MAX_RETRIES_LIMIT`].
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Value sent in the `User-Agent` header.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Proxy URL, if one is configured.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether HTTP redirects are followed automatically.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers added to every request, as `(name, value)` pairs, in the order
    /// they were added.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Maximum number of pooled connections. Never zero.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builder for [`ClientConfig`].
///
/// Obtained from [`ClientConfig::builder`]. Each setter replaces the previous
/// value, except [`header`](Self::header), which appends.
#[derive(Debug, Clone)]
#[must_use = "a builder does nothing until `.build()` is called"]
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
                follow_redirects: true,
                headers: Vec::new(),
                pool_size: DEFAULT_POOL_SIZE,
            },
        }
    }

    /// Sets the per-request timeout. Default: 30 seconds. Must be non-zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how many times a failed request is retried. Default: 3.
    /// Must be at most [`MAX_RETRIES_LIMIT`] (10).
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` value. Default: `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`. Default: no proxy.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Removes any proxy set earlier on this builder.
    pub fn no_proxy(mut self) -> Self {
        self.config.proxy = None;
        self
    }

    /// Sets whether redirects are followed. Default: `true`.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Appends a header sent with every request. Default: no headers.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the connection pool size. Default: 10. Must be non-zero.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and produces the config.
    ///
    /// # Errors
    ///
    /// Returns the first problem found, checked in this order:
    /// - [`ConfigError::InvalidBaseUrl`] if the base URL doesn't start with
    ///   `http://` or `https://`;
    /// - [`ConfigError::ZeroTimeout`] if the timeout is zero;
    /// - [`ConfigError::TooManyRetries`] if max retries exceeds
    ///   [`MAX_RETRIES_LIMIT`];
    /// - [`ConfigError::ZeroPoolSize`] if the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let c = &self.config;
        if !(c.base_url.starts_with("http://") || c.base_url.starts_with("https://")) {
            return Err(ConfigError::InvalidBaseUrl(c.base_url.clone()));
        }
        if c.timeout.is_zero() {
            return Err(ConfigError::ZeroTimeout);
        }
        if c.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::TooManyRetries(c.max_retries));
        }
        if c.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(self.config)
    }
}

/// Why a [`ClientConfig`] could not be created.
///
/// New variants may be added in future minor releases.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL doesn't start with `http://` or `https://`. Holds the
    /// rejected URL.
    InvalidBaseUrl(String),
    /// The timeout was zero.
    ZeroTimeout,
    /// More retries than [`MAX_RETRIES_LIMIT`] were requested. Holds the
    /// requested count.
    TooManyRetries(u32),
    /// The connection pool size was zero.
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
                    "max retries is {n}, but at most {MAX_RETRIES_LIMIT} are allowed"
                )
            }
            Self::ZeroPoolSize => f.write_str("connection pool size must be greater than zero"),
        }
    }
}

impl Error for ConfigError {}
