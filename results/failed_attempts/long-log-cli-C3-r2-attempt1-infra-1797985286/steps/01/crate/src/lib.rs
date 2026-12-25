//! Summarize application log files.
//!
//! The crate's building block is [`parse_line`], which turns a single log line
//! into a [`Record`]. Lines have the shape
//!
//! ```text
//! <timestamp> <LEVEL> <target>: <message>
//! ```
//!
//! where
//!
//! - `timestamp` is any non-empty token without spaces (its contents are not
//!   validated),
//! - `LEVEL` is one of `TRACE`, `DEBUG`, `INFO`, `WARN` or `ERROR` (uppercase
//!   only, see [`Level`]),
//! - `target` is a non-empty token without spaces, immediately followed by `:`,
//! - `message` is the rest of the line and may be empty.
//!
//! Fields are separated by exactly one space. Lines that don't follow this
//! shape are rejected with a [`ParseError`] describing why.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z INFO http.server: request served in 12ms")?;
//! assert_eq!(record.timestamp(), "2026-11-21T10:00:00Z");
//! assert_eq!(record.level(), Level::Info);
//! assert_eq!(record.target(), "http.server");
//! assert_eq!(record.message(), "request served in 12ms");
//! # Ok::<(), logsum::ParseError>(())
//! ```

mod record;

#[doc(inline)]
pub use record::{Level, ParseError, Record, parse_line};
