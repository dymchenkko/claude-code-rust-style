//! Summarize application log files.
//!
//! Log lines have the form `<timestamp> <LEVEL> <target>: <message>`; use
//! [`parse_line`] to turn one into a [`LogRecord`], or [`Summary`] to count
//! the records in a whole file.

mod level;
mod record;
mod summary;

pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
pub use summary::Summary;
