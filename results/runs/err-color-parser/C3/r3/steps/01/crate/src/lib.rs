//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! The entry point is [`parse_color`], which turns text into an [`Rgb`]
//! value. [`Rgb`] also implements [`FromStr`](std::str::FromStr), so
//! `"#f80".parse::<Rgb>()` works too.
//!
//! # Accepted syntax
//!
//! | Form           | Example            | Result            |
//! | -------------- | ------------------ | ----------------- |
//! | `#rgb`         | `#f80`             | `(255, 136, 0)`   |
//! | `#rrggbb`      | `#ff8800`          | `(255, 136, 0)`   |
//! | `rgb(r, g, b)` | `rgb(255, 136, 0)` | `(255, 136, 0)`   |
//! | name           | `green`            | `(0, 128, 0)`     |
//!
//! Supported names are `black`, `white`, `red`, `green` and `blue`. Leading
//! and trailing spaces are ignored; hex digits, `rgb` and names are
//! case-insensitive. Components of `rgb(...)` are decimal integers from 0 to
//! 255 and may be surrounded by spaces.
//!
//! # Errors
//!
//! Invalid input yields a [`ParseError`] that reports the byte offset where
//! the problem starts (in the original, untrimmed text) and what kind of
//! problem it is, which is enough to highlight the faulty span in a text box.
//!
//! ```
//! use colorparse::parse_color;
//!
//! let input = "#ff88zz";
//! let err = parse_color(input).unwrap_err();
//! assert!(err.is_invalid_hex_digit());
//! assert_eq!(&input[err.offset()..], "zz");
//! ```

mod error;
mod parse;
mod rgb;

#[doc(inline)]
pub use error::ParseError;
#[doc(inline)]
pub use parse::parse_color;
#[doc(inline)]
pub use rgb::Rgb;
