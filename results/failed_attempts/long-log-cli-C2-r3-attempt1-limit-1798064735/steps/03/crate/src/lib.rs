//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. Log lines
//! have the form
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! that is, a timestamp, a [`Level`], a target followed by `:`, and a message.
//! Use [`parse_line`] to turn a line into a [`LogRecord`], and [`Summary`] to
//! count the records of whole files.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z ERROR db: connection lost")?;
//! assert!(record.level() >= Level::Warn);
//! # Ok::<(), logsum::ParseLineError>(())
//! ```

pub mod cli;
mod filter;
mod level;
mod record;
mod summary;

pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
pub use summary::Summary;
