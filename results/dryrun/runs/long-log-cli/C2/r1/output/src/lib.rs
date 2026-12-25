//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. Each log
//! line has the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! and is turned into a [`Record`] by [`parse_line`].
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! # Ok::<(), logsum::ParseError>(())
//! ```

pub mod cli;
mod filter;
mod level;
mod record;
mod summary;

pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{ParseError, Record, parse_line};
pub use summary::Summary;
