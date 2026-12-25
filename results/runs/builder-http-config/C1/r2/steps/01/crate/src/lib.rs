//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`], which describes how the client
//! connects. A `ClientConfig` is validated when it is created, so any value of
//! that type is guaranteed to be valid.
//!
//! Use [`ClientConfig::new`] when the defaults are fine, or
//! [`ClientConfig::builder`] to change any combination of optional settings:
//!
//! ```
//! use std::time::Duration;
//!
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
//! assert_eq!(config.user_agent(), "httpconf/0.1");
//! # Ok(())
//! # }
//! ```

use std::error::Error;
use std::fmt;
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
const DEFAULT_FOLLOW_REDIRECTS: bool = true;
const DEFAULT_POOL_SIZE: usize = 10;

/// The largest accepted value for [`ClientConfig::max_retries`].
const MAX_RETRIES_LIMIT: u32 = 10;

/// A validated description of how the HTTP client should connect.
///
/// A `ClientConfig` can only be obtained through [`ClientConfig::new`] or
/// [`ClientConfigBuilder::build`], both of which reject invalid settings.
/// Every `ClientConfig` is therefore valid:
///
/// * the base URL starts with `http://` or `https://`,
/// * the timeout is non-zero,
/// * the maximum number of retries is at most 10, and
/// * the connection pool size is non-zero.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// | Setting            | Default        |
    /// |--------------------|----------------|
    /// | timeout            | 30 seconds     |
    /// | max retries        | 3              |
    /// | user agent         | `httpconf/0.1` |
    /// | proxy              | none           |
    /// | follow redirects   | `true`         |
    /// | default headers    | empty          |
    /// | pool size          | 10             |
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
    /// let config = ClientConfig::new("https://api.example.com").unwrap();
    /// assert_eq!(config.max_retries(), 3);
    /// ```
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Returns a builder for a config with the given `base_url`.
    ///
    /// All optional settings start at their defaults (see
    /// [`ClientConfig::new`]). Validation happens in
    /// [`ClientConfigBuilder::build`].
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url.into())
    }

    /// Returns the base URL that requests are made relative to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the request timeout. Always non-zero.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns the maximum number of retries. Always at most 10.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the value sent in the `User-Agent` header.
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

    /// Returns the size of the connection pool. Always non-zero.
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

/// Builds a [`ClientConfig`] with any combination of optional settings
/// changed.
///
/// Create one with [`ClientConfig::builder`], call the setters you need, then
/// call [`build`](ClientConfigBuilder::build). Settings you do not set keep
/// their defaults. Setting the same option twice keeps the last value, except
/// for [`header`](ClientConfigBuilder::header), which appends.
///
/// # Examples
///
/// ```
/// use httpconf::ClientConfig;
///
/// let config = ClientConfig::builder("http://localhost:8080")
///     .follow_redirects(false)
///     .proxy("http://proxy.internal:3128")
///     .build()
///     .unwrap();
///
/// assert!(!config.follow_redirects());
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
/// ```
#[derive(Clone, Debug)]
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

    /// Sets the request timeout. Must be non-zero. Defaults to 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets the maximum number of retries. Must be at most 10. Defaults to 3.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` header value. Defaults to `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`. Defaults to no
    /// proxy.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Removes any proxy set earlier on this builder.
    pub fn no_proxy(mut self) -> Self {
        self.config.proxy = None;
        self
    }

    /// Sets whether the client follows HTTP redirects. Defaults to `true`.
    pub fn follow_redirects(mut self, follow_redirects: bool) -> Self {
        self.config.follow_redirects = follow_redirects;
        self
    }

    /// Appends a header sent with every request. Defaults to no headers.
    ///
    /// Headers keep the order in which they are added. Adding a header with a
    /// name that is already present adds a second entry rather than
    /// replacing the first.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the connection pool size. Must be non-zero. Defaults to 10.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns the first problem found, checked in this order:
    ///
    /// * [`ConfigError::InvalidBaseUrl`] if the base URL does not start with
    ///   `http://` or `https://`,
    /// * [`ConfigError::ZeroTimeout`] if the timeout is zero,
    /// * [`ConfigError::TooManyRetries`] if max retries is greater than 10,
    /// * [`ConfigError::ZeroPoolSize`] if the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        if !(config.base_url.starts_with("http://") || config.base_url.starts_with("https://")) {
            return Err(ConfigError::InvalidBaseUrl {
                url: config.base_url,
            });
        }
        if config.timeout.is_zero() {
            return Err(ConfigError::ZeroTimeout);
        }
        if config.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::TooManyRetries {
                max_retries: config.max_retries,
            });
        }
        if config.pool_size == 0 {
            return Err(ConfigError::ZeroPoolSize);
        }
        Ok(config)
    }
}

/// The reason a [`ClientConfig`] could not be created.
///
/// New variants may be added in future releases, so matches on this type must
/// include a wildcard arm.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The base URL does not start with `http://` or `https://`.
    #[non_exhaustive]
    InvalidBaseUrl {
        /// The rejected URL.
        url: String,
    },
    /// The timeout is zero.
    ZeroTimeout,
    /// The maximum number of retries is greater than 10.
    #[non_exhaustive]
    TooManyRetries {
        /// The rejected retry count.
        max_retries: u32,
    },
    /// The connection pool size is zero.
    ZeroPoolSize,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBaseUrl { url } => {
                write!(f, "base URL {url:?} must start with http:// or https://")
            }
            Self::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            Self::TooManyRetries { max_retries } => write!(
                f,
                "max retries must be at most {MAX_RETRIES_LIMIT}, got {max_retries}"
            ),
            Self::ZeroPoolSize => f.write_str("connection pool size must be greater than zero"),
        }
    }
}

impl Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_fails_on_first_error_in_documented_order() {
        let err = ClientConfig::builder("ftp://example.com")
            .timeout(Duration::ZERO)
            .pool_size(0)
            .build()
            .unwrap_err();
        assert!(matches!(err, ConfigError::InvalidBaseUrl { .. }));

        let err = ClientConfig::builder("https://example.com")
            .timeout(Duration::ZERO)
            .pool_size(0)
            .build()
            .unwrap_err();
        assert_eq!(err, ConfigError::ZeroTimeout);
    }

    #[test]
    fn error_messages_are_descriptive() {
        assert_eq!(
            ConfigError::TooManyRetries { max_retries: 11 }.to_string(),
            "max retries must be at most 10, got 11"
        );
        assert_eq!(
            ConfigError::InvalidBaseUrl {
                url: "example.com".to_owned()
            }
            .to_string(),
            "base URL \"example.com\" must start with http:// or https://"
        );
    }
}
