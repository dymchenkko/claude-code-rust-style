//! Configuration for our HTTP client.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines: `ClientConfig::builder()`
//! returning a `ClientConfigBuilder` with `x()` methods and a validating `build()`
//! (M-INIT-BUILDER, M-BUILD-RESULT).

use std::backtrace::Backtrace;
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    InvalidBaseUrl,
    ZeroTimeout,
    TooManyRetries,
    ZeroPoolSize,
}

/// A configuration was rejected.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ConfigError {
    fn new(kind: ErrorKind) -> Self {
        Self { kind, backtrace: Backtrace::capture() }
    }

    /// The base URL was not an HTTP(S) URL.
    pub fn is_invalid_base_url(&self) -> bool {
        self.kind == ErrorKind::InvalidBaseUrl
    }

    /// A numeric setting was out of range.
    pub fn is_out_of_range(&self) -> bool {
        !self.is_invalid_base_url()
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::InvalidBaseUrl => "base URL must start with http:// or https://",
            ErrorKind::ZeroTimeout => "timeout must be non-zero",
            ErrorKind::TooManyRetries => "at most 10 retries are allowed",
            ErrorKind::ZeroPoolSize => "pool size must be non-zero",
        };
        writeln!(f, "{what}")?;
        write!(f, "{}", self.backtrace)
    }
}

impl std::error::Error for ConfigError {}

/// A validated HTTP client configuration.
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
    /// Creates a configuration with default options.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if `base_url` is not an HTTP(S) URL.
    pub fn new(base_url: impl AsRef<str>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts a builder for a configuration with the given base URL.
    pub fn builder(base_url: impl AsRef<str>) -> ClientConfigBuilder {
        ClientConfigBuilder {
            config: ClientConfig {
                base_url: base_url.as_ref().to_string(),
                timeout: Duration::from_secs(30),
                max_retries: 3,
                user_agent: "httpconf/0.1".to_string(),
                proxy: None,
                follow_redirects: true,
                headers: Vec::new(),
                pool_size: 10,
            },
        }
    }

    /// The base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The request timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Retries per request.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// The `User-Agent` header value.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The proxy URL, if any.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether redirects are followed.
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers sent with every request.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Connection pool size.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builds a [`ClientConfig`]. Created by [`ClientConfig::builder`].
#[derive(Debug, Clone)]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the request timeout.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the retries per request.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value.
    pub fn user_agent(mut self, user_agent: impl AsRef<str>) -> Self {
        self.config.user_agent = user_agent.as_ref().to_string();
        self
    }

    /// Sets a proxy URL.
    pub fn proxy(mut self, proxy: impl AsRef<str>) -> Self {
        self.config.proxy = Some(proxy.as_ref().to_string());
        self
    }

    /// Sets whether redirects are followed.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Adds a default header.
    pub fn header(mut self, name: impl AsRef<str>, value: impl AsRef<str>) -> Self {
        self.config.headers.push((name.as_ref().to_string(), value.as_ref().to_string()));
        self
    }

    /// Sets the connection pool size.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates and returns the configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if any value is invalid.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let c = &self.config;
        if !(c.base_url.starts_with("http://") || c.base_url.starts_with("https://")) {
            return Err(ConfigError::new(ErrorKind::InvalidBaseUrl));
        }
        if c.timeout.is_zero() {
            return Err(ConfigError::new(ErrorKind::ZeroTimeout));
        }
        if c.max_retries > 10 {
            return Err(ConfigError::new(ErrorKind::TooManyRetries));
        }
        if c.pool_size == 0 {
            return Err(ConfigError::new(ErrorKind::ZeroPoolSize));
        }
        Ok(self.config)
    }
}
