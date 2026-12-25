//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! The entry point is [`parse_color`]; [`Rgb`] also implements
//! [`FromStr`](std::str::FromStr) with the same behavior. On failure,
//! [`ParseColorError`] reports the byte offset where the problem starts and a
//! [`ParseColorErrorKind`] describing it.

mod error;
mod parse;
mod rgb;

pub use error::{ParseColorError, ParseColorErrorKind};
pub use parse::parse_color;
pub use rgb::Rgb;
