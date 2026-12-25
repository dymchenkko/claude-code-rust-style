//! Summarize application log files.
//!
//! The library holds all of the parsing and summarizing logic; the `logsum`
//! binary is a thin command-line wrapper around it.

pub mod cli;
mod files;
mod filter;
mod level;
mod record;
mod summary;

pub use files::{FileError, FilesSummary, summarize_files, summarize_files_with_threads};
pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{ParseLineError, Record, parse_line};
pub use summary::Summary;
