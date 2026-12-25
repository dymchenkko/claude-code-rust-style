//! The color string parser.

use std::str::FromStr;

use crate::error::{ParseColorError, ParseColorErrorKind as Kind};
use crate::rgb::Rgb;

/// Color names accepted by [`parse_color`], in lowercase.
const NAMED_COLORS: &[(&str, Rgb)] = &[
    ("black", Rgb { r: 0, g: 0, b: 0 }),
    (
        "white",
        Rgb {
            r: 255,
            g: 255,
            b: 255,
        },
    ),
    ("red", Rgb { r: 255, g: 0, b: 0 }),
    ("green", Rgb { r: 0, g: 128, b: 0 }),
    ("blue", Rgb { r: 0, g: 0, b: 255 }),
];

/// Parses a color string into an [`Rgb`] value.
///
/// Leading and trailing spaces (U+0020) are ignored. The accepted forms are:
///
/// - `#rgb`, where each hexadecimal digit is doubled: `#f80` is
///   `(255, 136, 0)`.
/// - `#rrggbb`, for example `#ff8800`.
/// - `rgb(r, g, b)`, with three decimal integers from 0 to 255 and optional
///   spaces around the numbers and commas, for example `rgb(255, 136, 0)`.
///   The function name must be lowercase and directly followed by `(`.
/// - The names `black`, `white`, `red`, `green` (`(0, 128, 0)`) and `blue`.
///
/// Hexadecimal digits and color names are case-insensitive.
///
/// # Errors
///
/// Returns a [`ParseColorError`] carrying the byte offset where the problem
/// starts and its [kind](crate::ParseColorErrorKind) when `text` is not one
/// of the forms above.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ParseColorErrorKind, Rgb};
///
/// assert_eq!(parse_color("#f80"), Ok(Rgb { r: 255, g: 136, b: 0 }));
///
/// let err = parse_color("rgb(255, 300, 0)").unwrap_err();
/// assert_eq!(err.offset(), 9);
/// assert_eq!(err.kind(), ParseColorErrorKind::ComponentOutOfRange);
/// ```
pub fn parse_color(text: &str) -> Result<Rgb, ParseColorError> {
    Parser::new(text).parse()
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Parses a color string; equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// A cursor over the trimmed region of the input.
///
/// Positions are byte offsets into the original, untrimmed input so they can
/// be reported directly in errors.
struct Parser<'a> {
    input: &'a str,
    pos: usize,
    end: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        let end = input.trim_end_matches(' ').len();
        let pos = end - input[..end].trim_start_matches(' ').len();
        Self { input, pos, end }
    }

    fn parse(mut self) -> Result<Rgb, ParseColorError> {
        match self.peek() {
            None => Err(self.error_here(Kind::Empty)),
            Some(b'#') => self.parse_hex(),
            Some(c) if c.is_ascii_alphabetic() => self.parse_word(),
            Some(_) => Err(self.error_here(Kind::UnrecognizedFormat)),
        }
    }

    /// Parses `#rgb` or `#rrggbb`; the cursor is on `#`.
    fn parse_hex(&mut self) -> Result<Rgb, ParseColorError> {
        self.pos += 1;
        let digits_start = self.pos;
        let mut digits = [0u8; 6];
        let mut count = 0;
        while let Some(c) = self.peek() {
            let Some(value) = hex_value(c) else {
                return Err(self.error_here(Kind::InvalidHexDigit));
            };
            if count < digits.len() {
                digits[count] = value;
            }
            count += 1;
            self.pos += 1;
        }
        let [r, g, b] = match count {
            3 => [digits[0] * 17, digits[1] * 17, digits[2] * 17],
            6 => [
                digits[0] << 4 | digits[1],
                digits[2] << 4 | digits[3],
                digits[4] << 4 | digits[5],
            ],
            _ => {
                return Err(ParseColorError::new(digits_start, Kind::InvalidHexLength));
            }
        };
        Ok(Rgb { r, g, b })
    }

    /// Parses a color name or `rgb(...)`; the cursor is on an ASCII letter.
    fn parse_word(&mut self) -> Result<Rgb, ParseColorError> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        let word = &self.input[start..self.pos];
        let color = if word == "rgb" {
            self.parse_rgb_args()?
        } else {
            NAMED_COLORS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(word))
                .map(|&(_, color)| color)
                .ok_or_else(|| ParseColorError::new(start, Kind::UnknownName))?
        };
        if self.pos != self.end {
            return Err(self.error_here(Kind::TrailingCharacters));
        }
        Ok(color)
    }

    /// Parses `(r, g, b)`; the cursor is just after `rgb`.
    fn parse_rgb_args(&mut self) -> Result<Rgb, ParseColorError> {
        self.expect(b'(', Kind::ExpectedOpenParen)?;
        let r = self.parse_component()?;
        self.expect(b',', Kind::ExpectedComma)?;
        let g = self.parse_component()?;
        self.expect(b',', Kind::ExpectedComma)?;
        let b = self.parse_component()?;
        self.expect(b')', Kind::ExpectedCloseParen)?;
        Ok(Rgb { r, g, b })
    }

    /// Parses a decimal number from 0 to 255 with optional surrounding spaces.
    fn parse_component(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(digit) = self.peek().filter(u8::is_ascii_digit) {
            value = value
                .saturating_mul(10)
                .saturating_add(u32::from(digit - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error_here(Kind::ExpectedNumber));
        }
        let value = u8::try_from(value)
            .map_err(|_| ParseColorError::new(start, Kind::ComponentOutOfRange))?;
        self.skip_spaces();
        Ok(value)
    }

    /// Consumes `expected`, or fails with `kind` at the current position.
    fn expect(&mut self, expected: u8, kind: Kind) -> Result<(), ParseColorError> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error_here(kind))
        }
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    /// Returns the byte at the cursor, or `None` at the end of the color text.
    ///
    /// The cursor only advances past ASCII bytes, so it always stays on a
    /// `char` boundary.
    fn peek(&self) -> Option<u8> {
        if self.pos < self.end {
            Some(self.input.as_bytes()[self.pos])
        } else {
            None
        }
    }

    fn error_here(&self, kind: Kind) -> ParseColorError {
        ParseColorError::new(self.pos, kind)
    }
}

/// Returns the value of an ASCII hexadecimal digit of either case.
fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_new_trims_spaces_only() {
        let parser = Parser::new("  red \t ");
        assert_eq!((parser.pos, parser.end), (2, 7));
    }

    #[test]
    fn parser_new_all_spaces_is_empty() {
        let parser = Parser::new("   ");
        assert_eq!((parser.pos, parser.end), (0, 0));
    }

    #[test]
    fn hex_value_accepts_both_cases() {
        assert_eq!(hex_value(b'a'), Some(10));
        assert_eq!(hex_value(b'F'), Some(15));
        assert_eq!(hex_value(b'g'), None);
    }
}
