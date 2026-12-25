//! Summarize application log files.

pub mod cli;
mod files;
mod filter;
mod level;
mod record;
mod summary;

pub use files::{FileError, FilesSummary, default_threads, summarize_file, summarize_files};
pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{ParseError, Record, parse_line};
pub use summary::Summary;
