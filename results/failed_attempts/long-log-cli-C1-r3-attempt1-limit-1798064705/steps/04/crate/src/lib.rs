//! Summarize application log files.

pub mod cli;
mod files;
mod record;
mod summary;

pub use files::{FileError, FilesSummary, summarize_files, summarize_files_with_threads};
pub use record::{Level, ParseError, ParseLevelError, Record, parse_line};
pub use summary::{Filter, Summary};
