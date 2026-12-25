//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)` into an [`Rgb`] value.
//!
//! # Accepted forms
//!
//! Leading and trailing spaces (U+0020) are ignored. Hex digits and color names are
//! case-insensitive.
//!
//! | Form           | Example            | Result            |
//! |----------------|--------------------|-------------------|
//! | `#rgb`         | `#f80`             | `(255, 136, 0)`   |
//! | `#rrggbb`      | `#ff8800`          | `(255, 136, 0)`   |
//! | `rgb(r, g, b)` | `rgb(255, 136, 0)` | `(255, 136, 0)`   |
//! | name           | `green`            | `(0, 128, 0)`     |
//!
//! In the short `#rgb` form each digit is doubled, so `#f80` equals `#ff8800`. In the
//! `rgb(...)` form each component is a decimal integer from 0 to 255, and spaces may
//! appear around the numbers and commas. The supported names are `black`, `white`,
//! `red`, `green` and `blue`.
//!
//! # Example
//!
//! ```
//! use colorparse::{parse_color, Rgb};
//!
//! assert_eq!(parse_color("#f80")?, Rgb { r: 255, g: 136, b: 0 });
//!
//! let err = parse_color("rgb(255, 300, 0)").unwrap_err();
//! assert!(err.is_out_of_range());
//! assert_eq!(err.offset(), 9);
//! # Ok::<(), colorparse::ParseColorError>(())
//! ```

mod error;
mod parse;
mod rgb;

pub use error::ParseColorError;
pub use parse::parse_color;
pub use rgb::Rgb;
