//! Summarize application log files.
//!
//! The library holds all of the parsing and summarizing logic; the `logsum`
//! binary is a thin command-line wrapper around it.

mod level;
mod record;
mod summary;

pub use level::{Level, ParseLevelError};
pub use record::{ParseLineError, Record, parse_line};
pub use summary::Summary;
