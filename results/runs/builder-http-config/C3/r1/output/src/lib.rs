//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`], which describes how the HTTP client
//! connects: the base URL every request is resolved against, plus timeouts,
//! retry behavior, identification, proxying, redirects, default headers and
//! connection pooling.
//!
//! A [`ClientConfig`] is always valid. Validation happens once, when the
//! config is created, so code receiving a `ClientConfig` never has to re-check
//! it. Creation is therefore fallible and reports problems via [`ConfigError`].
//!
//! # Creating a config
//!
//! If the defaults suit you, only the base URL is needed:
//!
//! ```
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(config.max_retries(), 3);
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! To change any combination of optional settings, use the builder:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(0)
//!     .proxy("http://proxy.internal:3128")
//!     .header("Accept", "application/json")
//!     .build()?;
//!
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! # Defaults and constraints
//!
//! | Setting | Default | Constraint |
//! |---|---|---|
//! | base URL | (required) | must start with `http://` or `https://` |
//! | timeout | 30 seconds | must be non-zero |
//! | max retries | 3 | at most 10 |
//! | user agent | `httpconf/0.1` | |
//! | proxy URL | none | |
//! | follow redirects | `true` | |
//! | default headers | empty | |
//! | connection pool size | 10 | must be non-zero |

mod config;
mod error;

#[doc(inline)]
pub use config::{ClientConfig, ClientConfigBuilder};
#[doc(inline)]
pub use error::ConfigError;
