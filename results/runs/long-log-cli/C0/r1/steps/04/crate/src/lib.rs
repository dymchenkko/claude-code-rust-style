//! Summarize application log files.

pub mod cli;
mod files;
mod filter;
mod record;
mod summary;

pub use files::{
    FileError, Report, summarize_file, summarize_files, summarize_files_with_threads,
    summarize_reader,
};
pub use filter::Filter;
pub use record::{Level, MalformedLine, Record, UnknownLevel, parse_line};
pub use summary::Summary;
