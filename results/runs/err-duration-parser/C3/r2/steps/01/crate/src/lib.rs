//! Parses human-written durations such as `90s`, `1h30m`, `2d 4h` or `250ms`.
//!
//! The crate exposes a single entry point, [`parse_duration`], which turns text into a
//! [`std::time::Duration`] or reports a [`ParseError`] that pinpoints the byte offset and
//! kind of the problem, so it can be highlighted in a text field.
//!
//! # Format
//!
//! A duration consists of one or more *components*. Each component is a non-negative
//! decimal integer immediately followed by a unit:
//!
//! | Unit | Meaning      |
//! | ---- | ------------ |
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! Further rules:
//!
//! - Components may be written together (`1h30m`) or separated by one or more ASCII
//!   spaces (`1h 30m`). Leading and trailing spaces are ignored. No other whitespace or
//!   separator is accepted.
//! - Each unit may appear at most once, and units must appear from largest to smallest
//!   (`1h30m` is valid, `30m1h` and `1h1h` are not).
//! - Numbers must be integers; `1.5h` is rejected. Leading zeros are allowed.
//! - Units are case-sensitive; `1H` is rejected.
//! - The total must fit in a `u64` number of nanoseconds (roughly 584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//!
//! # fn main() -> Result<(), durparse::ParseError> {
//! assert_eq!(durparse::parse_duration("90s")?, Duration::from_secs(90));
//! assert_eq!(durparse::parse_duration("1h30m")?, Duration::from_secs(5400));
//! assert_eq!(durparse::parse_duration("2d 4h")?, Duration::from_secs(187_200));
//! assert_eq!(durparse::parse_duration("250ms")?, Duration::from_millis(250));
//! # Ok(())
//! # }
//! ```
//!
//! Reporting a problem back to the user:
//!
//! ```
//! let err = durparse::parse_duration("1h 30x").unwrap_err();
//! assert!(err.is_unknown_unit());
//! assert_eq!(err.offset(), 5); // `x` starts at byte 5
//! ```

mod error;
mod parse;

#[doc(inline)]
pub use error::ParseError;
#[doc(inline)]
pub use parse::parse_duration;
