//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! ```
//! use colorparse::{parse_color, ErrorKind, Rgb};
//!
//! assert_eq!(parse_color("#f80"), Ok(Rgb { r: 255, g: 136, b: 0 }));
//!
//! let err = parse_color("rgb(255, 300, 0)").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::ValueOutOfRange);
//! assert_eq!(err.offset(), 9);
//! ```

mod error;
mod parse;
mod rgb;

pub use error::{ErrorKind, ParseColorError};
pub use parse::parse_color;
pub use rgb::Rgb;
