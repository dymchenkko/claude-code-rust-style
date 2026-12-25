//! Parse human-written durations such as `1h30m`.
//!
//! The single entry point is [`parse_duration`], which turns text like `90s`,
//! `1h30m`, `2d 4h` or `250ms` into a [`std::time::Duration`]. When the text is
//! not a valid duration it returns a [`ParseError`] that tells you *where* the
//! problem starts (as a byte offset into the input) and *what kind* of problem
//! it is, so that it can be highlighted in a text field.
//!
//! # Format
//!
//! - A duration is one or more components. Each component is a non-negative
//!   decimal integer followed directly by a unit: `d` (days), `h` (hours),
//!   `m` (minutes), `s` (seconds) or `ms` (milliseconds).
//! - Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces are not accepted;
//!   trim the input first if you want to allow them.
//! - Each unit may appear at most once, and units must appear from largest to
//!   smallest (`1h30m` is valid, `30m1h` is not).
//! - The total must fit in a `u64` number of nanoseconds (about 584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("2d 4h")?, Duration::from_secs((2 * 24 + 4) * 3600));
//! assert_eq!(parse_duration("250ms")?, Duration::from_millis(250));
//!
//! let err = parse_duration("1h30x").unwrap_err();
//! assert!(err.is_unknown_unit());
//! assert_eq!(err.offset(), 4);
//! # Ok::<(), durparse::ParseError>(())
//! ```

mod error;
mod parse;

pub use error::ParseError;
pub use parse::parse_duration;
