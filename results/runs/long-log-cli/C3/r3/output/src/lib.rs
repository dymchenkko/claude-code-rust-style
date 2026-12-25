//! Summarize application log files.
//!
//! The crate parses log lines of the form
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! for example `2026-11-21T10:00:00Z INFO http.server: request served in 12ms`.
//!
//! - The timestamp is any non-empty token without spaces; it is not validated further.
//! - The level is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR` (uppercase), see [`Level`].
//! - The target is a non-empty token without spaces, followed directly by `:`.
//! - The message is the rest of the line after the single space following the `:`.
//!   It may be empty, and is kept verbatim (including any further leading spaces).
//!
//! Fields are separated by exactly one space. Use [`parse_line`] to turn a line
//! into a [`Record`]; lines that do not match are reported as a [`ParseError`]
//! describing why.
//!
//! To aggregate whole files, use [`Summary`]: it counts records per level and
//! per target, plus malformed lines, and summaries of several files can be
//! merged into one. A [`Filter`] restricts which records a summary counts.
//! [`summarize_files`] summarizes many files on several threads at once.
//!
//! The [`cli`] module holds the argument parsing for the `logsum` binary.
//!
//! # Examples
//!
//! ```
//! use logsum::{parse_line, Level};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.level, Level::Info);
//! assert_eq!(record.target, "http.server");
//! assert_eq!(record.message, "request served in 12ms");
//! # Ok::<(), logsum::ParseError>(())
//! ```

pub mod cli;
mod files;
mod filter;
mod level;
mod parse;
mod summary;

#[doc(inline)]
pub use files::{ReadError, summarize_files};
#[doc(inline)]
pub use filter::Filter;
#[doc(inline)]
pub use level::{Level, ParseLevelError};
#[doc(inline)]
pub use parse::{ParseError, Record, parse_line};
#[doc(inline)]
pub use summary::Summary;
