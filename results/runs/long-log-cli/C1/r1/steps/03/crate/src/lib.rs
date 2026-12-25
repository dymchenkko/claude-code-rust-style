//! Summarize application log files.
//!
//! Log lines have the form `<timestamp> <LEVEL> <target>: <message>`; use
//! [`parse_line`] to turn one into a [`LogRecord`], or [`Summary`] to count
//! the records in a whole file, optionally restricted by a [`Filter`]. The
//! [`cli`] module holds the logic behind the `logsum` binary.

pub mod cli;
mod filter;
mod level;
mod record;
mod summary;

pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
pub use summary::Summary;
