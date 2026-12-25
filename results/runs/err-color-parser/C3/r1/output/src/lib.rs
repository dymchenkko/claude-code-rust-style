//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! The entry point is [`parse_color`], which turns text into an [`Rgb`]
//! value. [`Rgb`] also implements [`FromStr`](std::str::FromStr), so
//! `"#f80".parse::<Rgb>()` works as well.
//!
//! # Accepted forms
//!
//! - `#rgb` and `#rrggbb` hex colors, e.g. `#f80` or `#ff8800`.
//! - `rgb(r, g, b)` with decimal values from 0 to 255, e.g. `rgb(255, 136, 0)`.
//! - The names `black`, `white`, `red`, `green` and `blue`.
//!
//! Leading and trailing spaces are ignored, and matching is case-insensitive.
//!
//! # Errors
//!
//! Invalid input yields a [`ParseError`] carrying an [`ErrorKind`] and the
//! byte offset where the problem starts, which is enough to highlight the
//! faulty part of the text in an editor or text box.
//!
//! # Examples
//!
//! ```
//! use colorparse::{parse_color, ErrorKind, Rgb};
//!
//! let orange: Rgb = "rgb(255, 136, 0)".parse()?;
//! assert_eq!(orange, parse_color("#ff8800")?);
//!
//! let err = parse_color("#ff88zz").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::InvalidHexDigit);
//! assert_eq!(err.offset(), 5);
//! # Ok::<(), colorparse::ParseError>(())
//! ```

mod error;
mod parse;
mod rgb;

#[doc(inline)]
pub use error::{ErrorKind, ParseError};
#[doc(inline)]
pub use parse::parse_color;
#[doc(inline)]
pub use rgb::Rgb;
