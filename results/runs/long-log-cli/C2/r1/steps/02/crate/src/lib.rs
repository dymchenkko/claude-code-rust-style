//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. Its
//! building block is [`parse_line`], which turns one line of a log file into
//! a [`LogRecord`], and [`Summary`] aggregates many lines:
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! # Ok::<(), logsum::ParseLineError>(())
//! ```

mod level;
mod record;
mod summary;

pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
pub use summary::Summary;
