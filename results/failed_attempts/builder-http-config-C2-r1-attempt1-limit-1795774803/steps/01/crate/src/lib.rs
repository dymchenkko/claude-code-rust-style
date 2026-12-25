//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`], which describes how the HTTP client
//! connects to a server. A config with all defaults is created with
//! [`ClientConfig::new`]; customized configs are created with
//! [`ClientConfig::builder`].
//!
//! Every [`ClientConfig`] is valid: invalid settings are rejected with a
//! [`ConfigError`] when the config is created.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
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
//! assert_eq!(config.pool_size(), 10); // untouched settings keep their defaults
//! # Ok(())
//! # }
//! ```

mod config;
mod error;

pub use config::{ClientConfig, ClientConfigBuilder};
pub use error::ConfigError;
