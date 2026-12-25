//! Configuration for our HTTP client.
//!
//! The central type is [`ClientConfig`], an immutable, always-valid description of how the
//! HTTP client should connect. Create one with defaults via [`ClientConfig::new`], or customize
//! any combination of optional settings via [`ClientConfig::builder`]:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! # fn main() -> Result<(), httpconf::ConfigError> {
//! // All optional settings at their defaults.
//! let simple = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(simple.max_retries(), 3);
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
//! Validation happens exactly once, when the config is created. Invalid input yields a
//! [`ConfigError`]; a [`ClientConfig`] value that exists is therefore always valid.

mod config;
mod error;

pub use config::{ClientConfig, ClientConfigBuilder};
pub use error::ConfigError;
