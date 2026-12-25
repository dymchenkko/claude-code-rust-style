//! Summarize application log files.
//!
//! The library holds all of the logic; the `logsum` binary is a thin
//! command-line wrapper around it.

mod record;
mod summary;

pub use record::{Level, ParseError, ParseLevelError, Record, parse_line};
pub use summary::Summary;
