//! Summarize application log files.

pub mod cli;
mod files;
mod filter;
mod parse;
mod summary;

pub use files::{FileError, FilesSummary, default_threads, summarize_file, summarize_files};
pub use filter::Filter;
pub use parse::{Level, LogRecord, ParseError, ParseLevelError, parse_line};
pub use summary::Summary;
