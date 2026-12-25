//! Parses color strings such as `#ff8800` or `rgb(255, 136, 0)` into [`Rgb`].
//!
//! The entry point is [`parse_color`]; [`Rgb`] also implements
//! [`FromStr`](std::str::FromStr), so `"#f80".parse::<Rgb>()` works too.
//!
//! # Accepted syntax
//!
//! Leading and trailing ASCII whitespace is ignored. Hex digits, color names
//! and the `rgb` keyword are case-insensitive.
//!
//! | Form | Example | Result |
//! | --- | --- | --- |
//! | `#rgb` (each digit doubled) | `#f80` | `(255, 136, 0)` |
//! | `#rrggbb` | `#ff8800` | `(255, 136, 0)` |
//! | `rgb(r, g, b)` with decimal `0..=255` | `rgb(255, 136, 0)` | `(255, 136, 0)` |
//! | `black` | | `(0, 0, 0)` |
//! | `white` | | `(255, 255, 255)` |
//! | `red` | | `(255, 0, 0)` |
//! | `green` | | `(0, 128, 0)` |
//! | `blue` | | `(0, 0, 255)` |
//!
//! Inside `rgb(...)`, whitespace is allowed around the numbers and commas but
//! not between `rgb` and `(`. Numbers are plain decimal digits (no sign,
//! fraction or percentage); leading zeros are allowed.
//!
//! # Errors
//!
//! Invalid input yields a [`ParseError`] carrying the byte offset where the
//! problem starts and the kind of problem, suitable for highlighting the bad
//! part of a text field:
//!
//! ```
//! let input = "#ff88zz";
//! let err = colorparse::parse_color(input).unwrap_err();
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
