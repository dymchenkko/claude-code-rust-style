//! Configuration for our HTTP client.
//!
//! Reference solution following the Google Rust style guide: an options struct that
//! implements `Default` ("Options structs should implement Default"), validated on creation.

use std::fmt;
use std::time::Duration;

/// Optional client settings. Use struct update syntax with `..ClientOptions::default()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientOptions {
    /// Request timeout; must be non-zero.
    pub timeout: Duration,
    /// Retries per request; at most 10.
    pub max_retries: u32,
    /// `User-Agent` header value.
    pub user_agent: String,
    /// Proxy URL, if any.
    pub proxy: Option<String>,
    /// Whether to follow HTTP redirects.
    pub follow_redirects: bool,
    /// Headers sent with every request.
    pub headers: Vec<(String, String)>,
    /// Connection pool size; must be non-zero.
    pub pool_size: usize,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            max_retries: 3,
            user_agent: "httpconf/0.1".to_string(),
            proxy: None,
            follow_redirects: true,
            headers: Vec::new(),
            pool_size: 10,
        }
    }
}

/// The reason a configuration was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL does not start with `http://` or `https://`.
    InvalidBaseUrl,
    /// The timeout is zero.
    ZeroTimeout,
    /// More than 10 retries.
    TooManyRetries,
    /// The pool size is zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ConfigError::InvalidBaseUrl => "base URL must start with http:// or https://",
            ConfigError::ZeroTimeout => "timeout must be non-zero",
            ConfigError::TooManyRetries => "at most 10 retries are allowed",
            ConfigError::ZeroPoolSize => "pool size must be non-zero",
        })
    }
}

impl std::error::Error for ConfigError {}

/// A validated HTTP client configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    base_url: String,
    options: ClientOptions,
}

impl ClientConfig {
    /// Creates a configuration with default options.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidBaseUrl`] if `base_url` is not an HTTP(S) URL.
    pub fn new(base_url: &str) -> Result<Self, ConfigError> {
        Self::try_new_with_options(base_url, ClientOptions::default())
    }

    /// Creates a configuration with the given options.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if any value is invalid.
    pub fn try_new_with_options(base_url: &str, options: ClientOptions) -> Result<Self, ConfigError> {
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err(ConfigError::InvalidBaseUrl);
        }
        if options.timeout.is_zero() {
            return Err(ConfigError::ZeroTimeout);
        }
        if options.max_retries > 10 {
            return Err(ConfigError::TooManyRetries);
        }
        if options.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(Self { base_url: base_url.to_string(), options })
    }

    /// The base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The request timeout.
    pub fn timeout(&self) -> Duration {
        self.options.timeout
    }

    /// Retries per request.
    pub fn max_retries(&self) -> u32 {
        self.options.max_retries
    }

    /// The `User-Agent` header value.
    pub fn user_agent(&self) -> &str {
        &self.options.user_agent
    }

    /// The proxy URL, if any.
    pub fn proxy(&self) -> Option<&str> {
        self.options.proxy.as_deref()
    }

    /// Whether redirects are followed.
    pub fn follow_redirects(&self) -> bool {
        self.options.follow_redirects
    }

    /// Headers sent with every request.
    pub fn headers(&self) -> &[(String, String)] {
        &self.options.headers
    }

    /// Connection pool size.
    pub fn pool_size(&self) -> usize {
        self.options.pool_size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customized() {
        let options = ClientOptions { max_retries: 5, ..ClientOptions::default() };
        let cfg = ClientConfig::try_new_with_options("https://x", options).expect("valid config");
        assert_eq!(cfg.max_retries(), 5);
    }
}
