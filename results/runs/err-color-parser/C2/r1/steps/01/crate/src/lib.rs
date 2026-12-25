//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)` into [`Rgb`] values.
//!
//! The entry point is [`parse_color`]. On failure it returns a [`ParseColorError`]
//! that reports the byte offset where the problem starts and its
//! [`ParseColorErrorKind`], which is enough to highlight the bad part of the
//! input in a text box.
//!
//! # Accepted forms
//!
//! Leading and trailing ASCII whitespace is ignored. Hex digits, color names and
//! the `rgb` function name are case-insensitive.
//!
//! | Form           | Example            | Result            |
//! |----------------|--------------------|-------------------|
//! | `#rgb`         | `#f80`             | `(255, 136, 0)`   |
//! | `#rrggbb`      | `#ff8800`          | `(255, 136, 0)`   |
//! | `rgb(r, g, b)` | `rgb(255, 136, 0)` | `(255, 136, 0)`   |
//! | name           | `green`            | `(0, 128, 0)`     |
//!
//! The supported names are `black`, `white`, `red`, `green` and `blue`.
//!
//! # Examples
//!
//! ```
//! use colorparse::{parse_color, ParseColorErrorKind, Rgb};
//!
//! assert_eq!(parse_color("#f80")?, Rgb { r: 255, g: 136, b: 0 });
//!
//! let err = parse_color("rgb(10, 300, 0)").unwrap_err();
//! assert_eq!(err.kind(), ParseColorErrorKind::NumberOutOfRange);
//! assert_eq!(err.offset(), 8);
//! # Ok::<(), colorparse::ParseColorError>(())
//! ```

mod error;
mod parse;
mod rgb;

pub use error::{ParseColorError, ParseColorErrorKind};
pub use parse::parse_color;
pub use rgb::Rgb;
