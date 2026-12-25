//! Summarize application log files.

mod record;

pub use record::{Level, ParseError, Record, parse_line};
