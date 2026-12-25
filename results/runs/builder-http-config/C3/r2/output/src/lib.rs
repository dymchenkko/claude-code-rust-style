//! Validated connection settings for our HTTP client.
//!
//! The central type is [`ClientConfig`], which describes how the client
//! connects: the base URL every request is resolved against, plus timeouts,
//! retries, proxying, redirects, default headers and connection pooling.
//!
//! A `ClientConfig` is validated once, when it is created, so code that
//! receives one can rely on every setting being usable. Invalid input is
//! reported as a [`ConfigError`].
//!
//! # Creating a config
//!
//! Use [`ClientConfig::new`] when the defaults are fine, and
//! [`ClientConfig::builder`] to change any combination of optional settings.
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! # fn main() -> Result<(), httpconf::ConfigError> {
//! // All optional settings at their defaults.
//! let plain = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(plain.max_retries(), 3);
//!
//! // Only the settings you care about are changed.
//! let custom = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .header("Accept", "application/json")
//!     .build()?;
//! assert_eq!(custom.timeout(), Duration::from_secs(5));
//! # Ok(())
//! # }
//! ```
//!
//! # Defaults and validation rules
//!
//! | Setting | Default | Valid values |
//! |---|---|---|
//! | base URL | required | starts with `http://` or `https://` |
//! | timeout | 30 seconds | greater than zero |
//! | max retries | 3 | 0 to 10 |
//! | user agent | `httpconf/0.1` | any |
//! | proxy URL | none | any |
//! | follow redirects | `true` | any |
//! | default headers | empty | any |
//! | connection pool size | 10 | greater than zero |

mod config;
mod error;

#[doc(inline)]
pub use config::{ClientConfig, ClientConfigBuilder};
#[doc(inline)]
pub use error::ConfigError;
