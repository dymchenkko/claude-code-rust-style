//! Summarizes application log files.
//!
//! The library holds all of the parsing and summarizing logic; the `logsum`
//! binary is a thin command-line front end on top of it, see [`cli`].
//!
//! # Log format
//!
//! Each log line has the shape
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! - `timestamp` is any non-empty token without spaces,
//! - `LEVEL` is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR` (uppercase),
//! - `target` is a non-empty token without spaces, directly followed by `:`,
//! - `message` is the rest of the line and may be empty.
//!
//! Fields are separated by exactly one space. Use [`parse_line`] to turn a
//! line into a [`Record`], a [`Summary`] to aggregate whole files, or
//! [`summarize_files`] to summarize many files in parallel.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! assert_eq!(record.message(), "request served in 12ms");
//! # Ok::<(), logsum::ParseError>(())
//! ```

pub mod cli;
mod files;
mod filter;
mod record;
mod summary;

#[doc(inline)]
pub use files::{ReadError, summarize_files};
#[doc(inline)]
pub use filter::Filter;
#[doc(inline)]
pub use record::{Level, ParseError, Record, parse_line};
#[doc(inline)]
pub use summary::Summary;
