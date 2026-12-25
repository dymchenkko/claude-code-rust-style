//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`], which describes how the client connects:
//! the base URL every request is resolved against, plus optional tuning such as
//! timeouts, retries, proxying and default headers.
//!
//! A [`ClientConfig`] is always valid. Invalid settings are rejected when the
//! config is created, so code receiving a `ClientConfig` never has to re-check it.
//!
//! # Creating a config
//!
//! Use [`ClientConfig::new`] when the defaults are fine, or
//! [`ClientConfig::builder`] to change any combination of optional settings:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! # fn main() -> Result<(), httpconf::ConfigError> {
//! let simple = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(simple.max_retries(), 3);
//!
//! let custom = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(0)
//!     .header("Accept", "application/json")
//!     .build()?;
//! assert_eq!(custom.timeout(), Duration::from_secs(5));
//! # Ok(())
//! # }
//! ```
//!
//! # Defaults and constraints
//!
//! | Setting | Default | Constraint |
//! |---|---|---|
//! | base URL | — (required) | must start with `http://` or `https://` |
//! | timeout | 30 seconds | must be non-zero |
//! | max retries | 3 | at most 10 |
//! | user agent | `httpconf/0.1` | — |
//! | proxy | none | — |
//! | follow redirects | `true` | — |
//! | default headers | empty | — |
//! | pool size | 10 | must be non-zero |

mod config;
mod error;

#[doc(inline)]
pub use config::{ClientConfig, ClientConfigBuilder};
#[doc(inline)]
pub use error::ConfigError;
