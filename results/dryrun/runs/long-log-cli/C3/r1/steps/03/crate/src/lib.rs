//! Summarize application log files.
//!
//! This crate holds the logic behind the `logsum` command-line tool. Its
//! starting point is [`parse_line`], which turns one log line of the form
//!
//! ```text
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! ```
//!
//! into a [`Record`] holding the timestamp, [`Level`], target and message.
//! Lines that do not match the format yield a [`ParseError`] stating the reason.
//!
//! To summarize whole files, feed their text into a [`Summary`], which counts
//! records per level and per target as well as malformed lines. Summaries of
//! several files can be combined with [`Summary::merge`]. A [`Filter`]
//! restricts which records a summary counts.
//!
//! # Examples
//!
//! ```
//! use logsum::{Level, parse_line};
//!
//! let log = "\
//! 2026-11-21T10:00:00Z INFO http.server: request served in 12ms
//! garbage
//! 2026-11-21T10:00:05Z WARN http.server: slow request
//! ";
//!
//! let mut warnings = 0;
//! let mut malformed = 0;
//! for line in log.lines() {
//!     match parse_line(line) {
//!         Ok(record) if record.level() >= Level::Warn => warnings += 1,
//!         Ok(_) => {}
//!         Err(_) => malformed += 1,
//!     }
//! }
//! assert_eq!((warnings, malformed), (1, 1));
//! ```

mod filter;
mod level;
mod record;
mod summary;

#[doc(inline)]
pub use filter::Filter;
#[doc(inline)]
pub use level::{Level, ParseLevelError};
#[doc(inline)]
pub use record::{ParseError, Record, parse_line};
#[doc(inline)]
pub use summary::Summary;
