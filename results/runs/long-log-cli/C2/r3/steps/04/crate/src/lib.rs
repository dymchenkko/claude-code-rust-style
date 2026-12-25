//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. The
//! binary is a thin layer on top of it.
//!
//! # Log format
//!
//! Each log line has the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! for example `2026-11-21T10:00:00Z INFO http.server: request served in 12ms`.
//! Use [`parse_line`] to turn a single line into a [`LogRecord`], and
//! [`Summary`] to count the records of whole files.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z WARN db.pool: pool exhausted")?;
//! assert_eq!(record.level(), Level::Warn);
//! assert_eq!(record.target(), "db.pool");
//! # Ok::<(), logsum::ParseLineError>(())
//! ```

pub mod cli;
mod files;
mod filter;
mod level;
mod record;
mod summary;

pub use files::{FilesSummary, ReadError, summarize_file, summarize_files};
pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
pub use summary::Summary;
