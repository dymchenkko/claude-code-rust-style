//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. It
//! currently provides parsing of individual log lines via [`parse_line`],
//! which turns a line such as
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! into a [`Record`] carrying its timestamp, [`Level`], target and message,
//! aggregation of whole log files into a [`Summary`], and parallel
//! summarizing of many files with [`summarize_files`].
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z WARN db.pool: pool exhausted")?;
//! assert_eq!(record.level(), Level::Warn);
//! assert_eq!(record.target(), "db.pool");
//! # Ok::<(), logsum::MalformedLineError>(())
//! ```

pub mod cli;
mod files;
mod filter;
mod level;
mod record;
mod summary;

pub use files::{FilesSummary, ReadError, default_threads, summarize_files};
pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{MalformedLineError, Record, parse_line};
pub use summary::Summary;
