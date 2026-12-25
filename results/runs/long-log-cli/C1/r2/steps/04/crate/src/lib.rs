//! Summarize application log files.
//!
//! The library holds all of the logic; the `logsum` binary is a thin
//! command-line wrapper around [`cli::run`].

pub mod cli;
mod filter;
mod record;
mod summary;

pub use filter::Filter;
pub use record::{Level, ParseError, ParseLevelError, Record, parse_line};
pub use summary::Summary;
