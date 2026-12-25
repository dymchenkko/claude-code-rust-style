//! Summarize application log files.
//!
//! The library holds all of `logsum`'s logic; the binary is a thin wrapper on top.
//!
//! Log lines have the shape
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! and are parsed with [`parse_line`]:
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! # Ok::<(), logsum::MalformedLineError>(())
//! ```

pub mod cli;
mod filter;
mod level;
mod record;
mod summary;

pub use filter::Filter;
pub use level::{Level, ParseLevelError};
pub use record::{MalformedLineError, Record, parse_line};
pub use summary::Summary;
