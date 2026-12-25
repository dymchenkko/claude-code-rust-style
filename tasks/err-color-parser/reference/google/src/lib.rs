//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! Reference solution following the Google Rust style guide.

mod rgb;

use std::fmt;
use std::str::FromStr;

pub use rgb::Rgb;

/// The kind of problem found in a color string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty.
    Empty,
    /// A hex color does not have 3 or 6 digits.
    WrongDigitCount,
    /// A hex digit is invalid.
    InvalidDigit,
    /// `rgb(` is not closed.
    MissingParenthesis,
    /// `rgb()` does not have exactly three channels.
    WrongChannelCount,
    /// A channel is not an integer from 0 to 255.
    InvalidChannel,
    /// The text is not a known color name.
    UnknownName,
}

/// Error returned by [`parse_color`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use]
pub struct ParseColorError {
    offset: usize,
    kind: ErrorKind,
}

impl ParseColorError {
    /// Byte offset in the input where the problem starts.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid color ({:?}) at byte {}", self.kind, self.offset)
    }
}

impl std::error::Error for ParseColorError {}

/// Parses a color string.
///
/// # Errors
///
/// Returns [`ParseColorError`] if the text is not a supported color form.
pub fn parse_color(text: &str) -> Result<Rgb, ParseColorError> {
    parse_inner(text).map_err(|(offset, kind)| ParseColorError { offset, kind })
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

fn hex_digit(b: u8) -> Option<u8> {
    (b as char).to_digit(16).and_then(|d| u8::try_from(d).ok())
}

fn parse_inner(input: &str) -> Result<Rgb, (usize, ErrorKind)> {
    let start = input.len() - input.trim_start().len();
    let text = input.trim();
    if text.is_empty() {
        return Err((0, ErrorKind::Empty));
    }
    if let Some(hex) = text.strip_prefix('#') {
        let base = start + 1;
        if hex.len() != 3 && hex.len() != 6 {
            return Err((base, ErrorKind::WrongDigitCount));
        }
        let mut digits = Vec::with_capacity(6);
        for (i, b) in hex.bytes().enumerate() {
            let Some(d) = hex_digit(b) else {
                return Err((base + i, ErrorKind::InvalidDigit));
            };
            digits.push(d);
        }
        let channel = |hi: u8, lo: u8| hi * 16 + lo;
        return Ok(if digits.len() == 3 {
            Rgb { r: channel(digits[0], digits[0]), g: channel(digits[1], digits[1]), b: channel(digits[2], digits[2]) }
        } else {
            Rgb { r: channel(digits[0], digits[1]), g: channel(digits[2], digits[3]), b: channel(digits[4], digits[5]) }
        });
    }
    let lower = text.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("rgb(") {
        let base = start + 4;
        let Some(body) = rest.strip_suffix(')') else {
            return Err((start + text.len(), ErrorKind::MissingParenthesis));
        };
        let mut channels = [0u8; 3];
        let mut offset = base;
        let parts: Vec<&str> = body.split(',').collect();
        if parts.len() != 3 {
            return Err((base, ErrorKind::WrongChannelCount));
        }
        for (slot, part) in channels.iter_mut().zip(&parts) {
            let value = part.trim();
            let value_offset = offset + (part.len() - part.trim_start().len());
            *slot = value.parse::<u8>().map_err(|_| (value_offset, ErrorKind::InvalidChannel))?;
            offset += part.len() + 1;
        }
        return Ok(Rgb { r: channels[0], g: channels[1], b: channels[2] });
    }
    match lower.as_str() {
        "black" => Ok(Rgb { r: 0, g: 0, b: 0 }),
        "white" => Ok(Rgb { r: 255, g: 255, b: 255 }),
        "red" => Ok(Rgb { r: 255, g: 0, b: 0 }),
        "green" => Ok(Rgb { r: 0, g: 128, b: 0 }),
        "blue" => Ok(Rgb { r: 0, g: 0, b: 255 }),
        _ => Err((start, ErrorKind::UnknownName)),
    }
}
