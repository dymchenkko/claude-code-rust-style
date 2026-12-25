//! Configuration for our HTTP client.
//!
//! This crate provides [`ClientConfig`], an always-valid description of how
//! the HTTP client should connect, and [`ClientConfigBuilder`] for creating
//! one with customized settings.
//!
//! # Examples
//!
//! A config with every optional setting at its default:
//!
//! ```
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::new("https://api.example.com")?;
//! assert_eq!(config.max_retries(), 3);
//! # Ok::<(), httpconf::ConfigError>(())
//! ```
//!
//! A customized config:
//!
//! ```
//! use std::time::Duration;
//! use httpconf::ClientConfig;
//!
//! let config = ClientConfig::builder("https://api.example.com")
//!     .timeout(Duration::from_secs(5))
//!     .max_retries(0)
//!     .header("Accept", "application/json")
//!     .build()?;
//! assert_eq!(config.timeout(), Duration::from_secs(5));
//! # Ok::<(), httpconf::ConfigError>(())
//! ```

mod config;
mod error;

pub use config::{ClientConfig, ClientConfigBuilder};
pub use error::ConfigError;
