//! Parse color strings such as `#ff8800` or `rgb(255, 136, 0)`.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines.

mod rgb;

use std::backtrace::Backtrace;
use std::fmt;

pub use rgb::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    WrongDigitCount,
    InvalidDigit,
    MissingParenthesis,
    WrongChannelCount,
    InvalidChannel,
    UnknownName,
}

/// Error returned by [`parse_color`].
#[derive(Debug)]
pub struct ParseColorError {
    offset: usize,
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ParseColorError {
    /// Byte offset in the input where the problem starts.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// A hex color was malformed.
    pub fn is_hex(&self) -> bool {
        matches!(self.kind, ErrorKind::WrongDigitCount | ErrorKind::InvalidDigit)
    }

    /// An `rgb()` color was malformed.
    pub fn is_functional(&self) -> bool {
        matches!(self.kind, ErrorKind::MissingParenthesis | ErrorKind::WrongChannelCount | ErrorKind::InvalidChannel)
    }

    /// The text was empty or not a known name.
    pub fn is_unknown(&self) -> bool {
        matches!(self.kind, ErrorKind::Empty | ErrorKind::UnknownName)
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid color ({:?}) at byte {}", self.kind, self.offset)?;
        write!(f, "{}", self.backtrace)
    }
}

impl std::error::Error for ParseColorError {}

/// Parses a color string.
///
/// # Errors
///
/// Returns [`ParseColorError`] if the text is not a supported color form.
pub fn parse_color(text: impl AsRef<str>) -> Result<Rgb, ParseColorError> {
    parse_inner(text.as_ref()).map_err(|(offset, kind)| ParseColorError { offset, kind, backtrace: Backtrace::capture() })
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
