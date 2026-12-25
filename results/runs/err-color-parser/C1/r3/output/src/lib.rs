//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! The entry point is [`parse_color`], which turns text into an [`Rgb`].
//! [`Rgb`] also implements [`std::str::FromStr`], so `"#f80".parse::<Rgb>()`
//! works too.
//!
//! # Accepted forms
//!
//! Leading and trailing ASCII spaces (`' '`) are ignored. Hex digits and
//! names are case-insensitive.
//!
//! | Form           | Example            | Result            |
//! |----------------|--------------------|-------------------|
//! | `#rgb`         | `#f80`             | `(255, 136, 0)`   |
//! | `#rrggbb`      | `#ff8800`          | `(255, 136, 0)`   |
//! | `rgb(r, g, b)` | `rgb(255, 136, 0)` | `(255, 136, 0)`   |
//! | name           | `green`            | `(0, 128, 0)`     |
//!
//! In the `#rgb` form each digit is doubled. In the `rgb(...)` form each
//! component is a decimal integer from 0 to 255, and spaces are allowed
//! around the numbers and commas but not between `rgb` and `(`. The
//! supported names are `black`, `white`, `red`, `green`, and `blue`.
//!
//! # Errors
//!
//! Invalid input yields a [`ParseColorError`] that reports the byte offset
//! in the original text where the problem starts and an [`ErrorKind`]
//! describing it.
//!
//! ```
//! use colorparse::{ErrorKind, Rgb, parse_color};
//!
//! assert_eq!(parse_color(" #f80 "), Ok(Rgb { r: 255, g: 136, b: 0 }));
//!
//! let err = parse_color("rgb(10, 300, 0)").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::ValueOutOfRange);
//! assert_eq!(err.offset(), 8);
//! ```

mod error;
mod parse;
mod rgb;

pub use error::{ErrorKind, ParseColorError};
pub use parse::parse_color;
pub use rgb::Rgb;
