//! Summarize application log files.
//!
//! Log lines have the form `<timestamp> <LEVEL> <target>: <message>`; use
//! [`parse_line`] to turn one into a [`LogRecord`].

mod level;
mod record;

pub use level::{Level, ParseLevelError};
pub use record::{LogRecord, ParseLineError, parse_line};
