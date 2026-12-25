//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)` into [`Rgb`].
//!
//! The accepted forms are:
//!
//! - `#rgb`, where each hex digit is doubled (`#f80` is `(255, 136, 0)`),
//! - `#rrggbb`,
//! - `rgb(r, g, b)` with decimal channels from 0 to 255, and
//! - the names `black`, `white`, `red`, `green` and `blue`.
//!
//! Leading and trailing spaces are ignored, and hex digits and names are
//! case-insensitive. On failure, [`ParseColorError`] reports the byte offset
//! where the problem starts and its [`ParseColorErrorKind`], which is enough
//! to highlight the offending part of the input in a text box.
//!
//! # Examples
//!
//! ```
//! use colorparse::{parse_color, ParseColorErrorKind, Rgb};
//!
//! assert_eq!(parse_color("#f80")?, Rgb { r: 255, g: 136, b: 0 });
//!
//! let err = parse_color("rgb(255, 300, 0)").unwrap_err();
//! assert_eq!(err.offset(), 9);
//! assert_eq!(err.kind(), ParseColorErrorKind::OutOfRange);
//! # Ok::<(), colorparse::ParseColorError>(())
//! ```

mod error;
mod parse;
mod rgb;

pub use error::{ParseColorError, ParseColorErrorKind};
pub use parse::parse_color;
pub use rgb::Rgb;
