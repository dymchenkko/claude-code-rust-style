//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! The entry point is [`parse_color`]. [`Rgb`] also implements [`FromStr`](std::str::FromStr),
//! so `"#f80".parse::<Rgb>()` works too.
//!
//! # Accepted forms
//!
//! Leading and trailing spaces are ignored. Hex digits and color names are case-insensitive.
//!
//! - `#rgb`: each hex digit is doubled, so `#f80` is `(255, 136, 0)`.
//! - `#rrggbb`: for example `#ff8800`.
//! - `rgb(r, g, b)`: three decimal integers from 0 to 255, with optional spaces around the
//!   numbers and commas, for example `rgb(255, 136, 0)`.
//! - The names `black`, `white`, `red`, `green` (0, 128, 0) and `blue`.
//!
//! # Errors
//!
//! Invalid input yields a [`ParseColorError`], which reports the byte offset where the problem
//! starts and a [`ParseColorErrorKind`] describing it:
//!
//! ```
//! use colorparse::{parse_color, ParseColorErrorKind};
//!
//! let err = parse_color("rgb(255, 300, 0)").unwrap_err();
//! assert_eq!(err.offset(), 9);
//! assert_eq!(err.kind(), ParseColorErrorKind::ValueOutOfRange);
//! ```

mod error;
mod parse;
mod rgb;

pub use error::{ParseColorError, ParseColorErrorKind};
pub use parse::parse_color;
pub use rgb::Rgb;
