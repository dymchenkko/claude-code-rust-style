//! The [`ClientConfig`] type and its builder.

use std::fmt::{self, Debug, Formatter};
use std::time::Duration;

use crate::ConfigError;

/// How long a request may take when no timeout is configured.
///
/// Generous enough for slow upstreams while still surfacing hung connections.
/// Documented as part of the public contract; changing it alters behavior for
/// every caller relying on the default.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Number of retries when none is configured. Part of the public contract.
const DEFAULT_MAX_RETRIES: u32 = 3;

/// Upper bound for `max_retries`.
///
/// Prevents a misconfigured client from hammering a failing upstream with an
/// unbounded number of retries.
const MAX_RETRIES_LIMIT: u32 = 10;

/// User agent sent when none is configured. Kept in sync with the crate's
/// major/minor version so servers can identify the client release line.
const DEFAULT_USER_AGENT: &str = "httpconf/0.1";

/// Number of pooled connections when none is configured. Part of the public
/// contract.
const DEFAULT_POOL_SIZE: usize = 10;

/// URL schemes accepted for the base URL.
const ALLOWED_SCHEMES: [&str; 2] = ["http://", "https://"];

/// Validated settings describing how the HTTP client connects.
///
/// A `ClientConfig` can only be obtained through [`ClientConfig::new`] or
/// [`ClientConfigBuilder::build`], both of which validate every setting, so
/// an existing `ClientConfig` is always valid. See the
/// [crate documentation](crate) for defaults and validation rules.
///
/// The [`Debug`] output hides header values and proxy credentials, since
/// these commonly carry secrets such as API tokens.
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
///     .max_retries(5)
///     .follow_redirects(false)
///     .build()?;
///
/// assert_eq!(config.base_url(), "https://api.example.com");
/// assert_eq!(config.max_retries(), 5);
/// assert!(!config.follow_redirects());
/// # Ok(())
/// # }
/// ```
#[derive(Clone, PartialEq, Eq, Hash)]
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
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::new("https://api.example.com")?;
    /// assert_eq!(config.user_agent(), "httpconf/0.1");
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if `base_url` does not start with
    /// `http://` or `https://`.
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConfigError> {
        Self::builder(base_url).build()
    }

    /// Starts building a config for `base_url`, with all optional settings at their defaults.
    ///
    /// Validation happens in [`ClientConfigBuilder::build`].
    ///
    /// # Examples
    ///
    /// ```
    /// use httpconf::ClientConfig;
    ///
    /// # fn main() -> Result<(), httpconf::ConfigError> {
    /// let config = ClientConfig::builder("http://localhost:8080")
    ///     .pool_size(2)
    ///     .build()?;
    /// assert_eq!(config.pool_size(), 2);
    /// # Ok(())
    /// # }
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

    /// Returns the base URL that requests are resolved against.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the per-request timeout; never zero.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Returns how often a failed request is retried; at most 10.
    #[must_use]
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Returns the `User-Agent` sent with each request.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Returns the proxy URL, or `None` if requests connect directly.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// Returns whether HTTP redirects are followed automatically.
    #[must_use]
    pub fn follow_redirects(&self) -> bool {
        self.follow_redirects
    }

    /// Returns the headers sent with every request, as `(name, value)` pairs in insertion order.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Returns the maximum number of pooled connections; never zero.
    #[must_use]
    pub fn pool_size(&self) -> usize {
        self.pool_size
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if !ALLOWED_SCHEMES
            .iter()
            .any(|scheme| self.base_url.starts_with(scheme))
        {
            return Err(ConfigError::invalid_base_url(&self.base_url));
        }
        if self.timeout.is_zero() {
            return Err(ConfigError::zero_timeout());
        }
        if self.max_retries > MAX_RETRIES_LIMIT {
            return Err(ConfigError::too_many_retries(
                self.max_retries,
                MAX_RETRIES_LIMIT,
            ));
        }
        if self.pool_size == 0 {
            return Err(ConfigError::zero_pool_size());
        }
        Ok(())
    }
}

impl Debug for ClientConfig {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let header_names: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("ClientConfig")
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .field("user_agent", &self.user_agent)
            .field("proxy", &self.proxy.as_deref().map(redact_userinfo))
            .field("follow_redirects", &self.follow_redirects)
            .field("header_names", &header_names)
            .field("pool_size", &self.pool_size)
            .finish()
    }
}

/// Replaces any `user:password@` part of `url` with `***@`.
fn redact_userinfo(url: &str) -> String {
    let authority_start = url.find("://").map_or(0, |i| i + 3);
    let authority_end = url[authority_start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| authority_start + i);
    match url[authority_start..authority_end].rfind('@') {
        Some(at) => format!(
            "{}***{}",
            &url[..authority_start],
            &url[authority_start + at..]
        ),
        None => url.to_owned(),
    }
}

/// Builds a [`ClientConfig`] with any combination of optional settings changed.
///
/// Created by [`ClientConfig::builder`]. Setters never fail; all validation
/// happens in [`build`](Self::build). Settings that are not called keep their
/// defaults.
///
/// # Examples
///
/// ```
/// use httpconf::ClientConfig;
///
/// # fn main() -> Result<(), httpconf::ConfigError> {
/// let config = ClientConfig::builder("https://api.example.com")
///     .user_agent("billing-service/2.1")
///     .proxy("http://proxy.internal:3128")
///     .header("Accept", "application/json")
///     .header("X-Tenant", "contoso")
///     .build()?;
///
/// assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
/// assert_eq!(config.headers().len(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
#[must_use = "a builder does nothing until `build()` is called"]
pub struct ClientConfigBuilder {
    config: ClientConfig,
}

impl ClientConfigBuilder {
    /// Sets the per-request timeout. Must be greater than zero.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Sets how often a failed request is retried. Must be at most 10.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.config.max_retries = max_retries;
        self
    }

    /// Sets the `User-Agent` sent with each request.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.config.user_agent = user_agent.into();
        self
    }

    /// Routes all requests through the proxy at `url`.
    pub fn proxy(mut self, url: impl Into<String>) -> Self {
        self.config.proxy = Some(url.into());
        self
    }

    /// Sets whether HTTP redirects are followed automatically.
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.config.follow_redirects = follow;
        self
    }

    /// Adds a header sent with every request.
    ///
    /// Headers are kept in the order they are added. Adding the same name
    /// twice keeps both entries, as HTTP allows repeated headers.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.push((name.into(), value.into()));
        self
    }

    /// Adds several headers sent with every request, after any already added.
    pub fn headers<I, N, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (N, V)>,
        N: Into<String>,
        V: Into<String>,
    {
        self.config.headers.extend(
            headers
                .into_iter()
                .map(|(name, value)| (name.into(), value.into())),
        );
        self
    }

    /// Sets the maximum number of pooled connections. Must be greater than zero.
    pub fn pool_size(mut self, pool_size: usize) -> Self {
        self.config.pool_size = pool_size;
        self
    }

    /// Validates the settings and returns the finished config.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if
    /// - the base URL does not start with `http://` or `https://`,
    /// - the timeout is zero,
    /// - max retries is greater than 10, or
    /// - the pool size is zero.
    ///
    /// If several settings are invalid, the first one in that order is reported.
    pub fn build(self) -> Result<ClientConfig, ConfigError> {
        self.config.validate()?;
        Ok(self.config)
    }
}

#[cfg(test)]
mod tests {
    use super::redact_userinfo;

    #[test]
    fn redacts_only_userinfo() {
        assert_eq!(
            redact_userinfo("http://u:p@proxy:3128/x"),
            "http://***@proxy:3128/x"
        );
        assert_eq!(
            redact_userinfo("http://proxy:3128/a@b"),
            "http://proxy:3128/a@b"
        );
        assert_eq!(redact_userinfo("proxy:3128"), "proxy:3128");
    }
}
