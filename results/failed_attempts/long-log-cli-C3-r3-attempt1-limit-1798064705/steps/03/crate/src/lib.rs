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
//!   Colons inside the target (e.g. `app::db`) are allowed; the last one ends it.
//! - Fields are separated by exactly one space each. The space after the target's
//!   `:` is required even when the message is empty.
//! - The message is the rest of the line, verbatim, and may be empty.
//!
//! Use [`parse_line`] to turn a line into a [`Record`]. Lines that don't follow the
//! format yield a [`ParseError`] whose [`Display`](std::fmt::Display) output states
//! the reason.
//!
//! To aggregate a whole file, use [`Summary`], which counts records per level and
//! per target as well as malformed lines. Summaries of several files can be
//! combined with [`Summary::merge`]. A [`Filter`] restricts which records a
//! summary counts.
//!
//! The [`cli`] module implements the `logsum` command-line tool on top of these.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let record = parse_line("2026-11-21T10:00:00Z WARN db.pool: pool exhausted")?;
//! assert_eq!(record.level, Level::Warn);
//! assert_eq!(record.target, "db.pool");
//! assert_eq!(record.message, "pool exhausted");
//!
//! let err = parse_line("2026-11-21T10:00:00Z NOTICE db.pool: hi").unwrap_err();
//! assert_eq!(err.to_string(), r#"unknown level "NOTICE""#);
//! # Ok::<(), logsum::ParseError>(())
//! ```

pub mod cli;
mod record;
mod summary;

#[doc(inline)]
pub use record::{Level, ParseError, ParseLevelError, Record, parse_line};
#[doc(inline)]
pub use summary::{Filter, Summary};
