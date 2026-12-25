//! Configuration for our HTTP client.
//!
//! This crate provides [`ClientConfig`], a validated description of how the
//! HTTP client should connect. A [`ClientConfig`] can only be obtained through
//! validation, so any instance you hold is guaranteed to be valid.
//!
//! Use [`ClientConfig::new`] when the defaults are fine, or
//! [`ClientConfig::builder`] to change any combination of optional settings.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! # fn main() -> Result<(), httpconf::ConfigError> {
//! // Defaults only.
//! let config = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(config.max_retries(), 3);
//!
//! // Customized.
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(5)
//!     .header("Accept", "application/json")
//!     .build()?;
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! # Ok(())
//! # }
//! ```

mod config;
mod error;

pub use config::{ClientConfig, ClientConfigBuilder};
pub use error::ConfigError;
