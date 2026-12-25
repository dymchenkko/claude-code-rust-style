use std::fmt;
use std::time::Duration;

use crate::error::{ConfigError, ErrorKind};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 3;
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";
const DEFAULT_FOLLOW_REDIRECTS: bool = true;
const DEFAULT_POOL_SIZE: usize = 10;

/// The largest accepted value for [`ClientConfigBuilder::max_retries`].
const MAX_RETRIES_LIMIT: u32 = 10;

/// Describes how the HTTP client connects to a server.
///
/// A `ClientConfig` is always valid. It can only be created through
/// [`ClientConfig::new`] or [`ClientConfigBuilder::build`], both of which
/// reject invalid settings.
///
/// | Setting              | Default        |
/// |----------------------|----------------|
/// | timeout              | 30 seconds     |
/// | max retries          | 3              |
/// | user agent           | `httpconf/0.1` |
/// | proxy URL            | none           |
/// | follow redirects     | `true`         |
/// | default headers      | empty          |
/// | connection pool size | 10             |
///
/// # Examples
///
/// ```
/// use httpconf::ClientConfig;
///
/// # fn main() -> Result<(), httpconf::ConfigError> {
/// let config = ClientConfig::new("https://api.example.com")?;
/// assert_eq!(config.max_retries(), 3);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, PartialEq, Eq)]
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
    /// Returns an error if `base_url` does not start with `http://` or
    /// `https://`.
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a customized config for `base_url`.
    ///
    /// Settings not changed on the builder keep their defaults. Validation
    /// happens in [`ClientConfigBuilder::build`].
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::builder("http://localhost:8080")
    ///     .follow_redirects(false)
    ///     .build()?;
    /// assert!(!config.follow_redirects());
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn builder(base_url: impl Into<String>) -> ClientConfigBuilder {
        ClientConfigBuilder::new(base_url.into())
    }

    /// The base URL that requests are made relative to.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// How long a request may take before it is abandoned. Never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// How many times a failed request is retried. At most 10.
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// The `User-Agent` sent with each request.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The proxy URL, if requests go through a proxy.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Headers sent with every request, as `(name, value)` pairs in the
    /// order they were added.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The maximum number of pooled connections. Never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }
}

// Header values and proxy URLs often carry credentials (e.g. `Authorization`
// tokens, `user:pass@proxy`), so they are redacted from debug output.
impl fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientConfig")
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .field("user_agent", &self.user_agent)
            .field("proxy", &self.proxy.as_ref().map(|_| Redacted))
            .field("follow_redirects", &self.follow_redirects)
            .field("headers", &RedactedHeaders(&self.headers))
            .field("pool_size", &self.pool_size)
            .finish()
    }
}

/// Builds a customized [`ClientConfig`].
///
/// Created with [`ClientConfig::builder`]. Each setter replaces the default
/// for one setting; call [`build`](Self::build) to validate and finish.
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
///     .user_agent("my-service/2.0")
///     .proxy("http://proxy.internal:3128")
///     .pool_size(32)
///     .build()?;
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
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

    /// Sets the request timeout. Must not be zero. Default: 30 seconds.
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

    /// Sets the `User-Agent` sent with each request. Default: `httpconf/0.1`.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes requests through the proxy at `proxy_url`. Default: no proxy.
    pub fn proxy(mut self, proxy_url: impl Into<String>) -> Self {
        self.config.proxy = Some(proxy_url.into());
        self
    }

    /// Sets whether HTTP redirects are followed automatically. Default: `true`.
    pub fn follow_redirects(mut self, follow_redirects: bool) -> Self {
        self.config.follow_redirects = follow_redirects;
        self
    }

    /// Adds a header sent with every request. Can be called repeatedly;
    /// headers keep the order they were added in. Default: no headers.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the maximum number of pooled connections. Must not be zero.
    /// Default: 10.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and creates the [`ClientConfig`].
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries is greater than 10, or
    /// - the pool size is zero.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        let config = self.config;
        let url = &config.base_url;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(ConfigError::new(ErrorKind::InvalidBaseUrl(url.clone())));
        }
        if config.timeout.is_zero() {
            return Err(ConfigError::new(ErrorKind::ZeroTimeout));
        }
        if config.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::new(ErrorKind::TooManyRetries {
                requested: config.max_retries,
                limit: MAX_RETRIES_LIMIT,
            }));
        }
        if config.pool_size == 0 {
            return Err(ConfigError::new(ErrorKind::ZeroPoolSize));
        }
        Ok(config)
    }
}

impl fmt::Debug for ClientConfigBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientConfigBuilder")
            .field("config", &self.config)
            .finish()
    }
}

struct Redacted;

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

struct RedactedHeaders<'a>(&'a [(String, String)]);

impl fmt::Debug for RedactedHeaders<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(name, _)| (name, Redacted)))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_secrets() {
        let config = ClientConfig::builder("https://api.example.com")
            .proxy("http://user:hunter2@proxy:3128")
            .header("Authorization", "Bearer s3cret")
            .build()
            .unwrap();
        let debug = format!("{config:?}");
        assert!(debug.contains("Authorization"));
        assert!(!debug.contains("s3cret"));
        assert!(!debug.contains("hunter2"));
    }
}
