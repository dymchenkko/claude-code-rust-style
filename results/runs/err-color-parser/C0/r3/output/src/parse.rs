use std::str::FromStr;

use crate::{ErrorKind, ParseError, Rgb};

const NAMES: &[(&str, Rgb)] = &[
    ("black", Rgb { r: 0, g: 0, b: 0 }),
    ("white", Rgb { r: 255, g: 255, b: 255 }),
    ("red", Rgb { r: 255, g: 0, b: 0 }),
    ("green", Rgb { r: 0, g: 128, b: 0 }),
    ("blue", Rgb { r: 0, g: 0, b: 255 }),
];

/// Parses a color string into an [`Rgb`].
///
/// Accepted forms (hex digits, `rgb`, and names are case-insensitive):
///
/// - `#rgb`, where each digit is doubled: `#f80` is `(255, 136, 0)`.
/// - `#rrggbb`, for example `#ff8800`.
/// - `rgb(r, g, b)` with three decimal integers from 0 to 255; spaces are
///   allowed around the numbers and commas.
/// - The names `black`, `white`, `red`, `green` (`(0, 128, 0)`) and `blue`.
///
/// Leading and trailing space characters (`' '`) are ignored. Other
/// whitespace such as tabs is not accepted.
///
/// # Errors
///
/// Returns a [`ParseError`] describing where (as a byte offset into `text`)
/// and why the input is invalid.
pub fn parse_color(text: &str) -> Result<Rgb, ParseError> {
    let start = text.len() - text.trim_start_matches(' ').len();
    let end = text.trim_end_matches(' ').len();
    if start >= end {
        return Err(ParseError::new(ErrorKind::Empty, text.len()));
    }
    let mut p = Parser { text, pos: start, end };
    let color = p.color()?;
    if p.pos != end {
        return Err(p.error(ErrorKind::TrailingCharacters));
    }
    Ok(color)
}

impl FromStr for Rgb {
    type Err = ParseError;

    /// Equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    /// End of the trimmed input; the parser never looks past it.
    end: usize,
}

impl Parser<'_> {
    fn error(&self, kind: ErrorKind) -> ParseError {
        ParseError::new(kind, self.pos)
    }

    fn rest(&self) -> &[u8] {
        &self.text.as_bytes()[self.pos..self.end]
    }

    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    fn color(&mut self) -> Result<Rgb, ParseError> {
        let rest = self.rest();
        if rest[0] == b'#' {
            self.pos += 1;
            return self.hex();
        }
        if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case(b"rgb") {
            self.pos += 3;
            return self.rgb_function();
        }
        for &(name, color) in NAMES {
            if rest.eq_ignore_ascii_case(name.as_bytes()) {
                self.pos = self.end;
                return Ok(color);
            }
        }
        Err(self.error(ErrorKind::UnknownFormat))
    }

    /// Parses the digits after `#`.
    fn hex(&mut self) -> Result<Rgb, ParseError> {
        let digits_start = self.pos;
        let mut digits = [0u8; 6];
        let mut count = 0;
        for (i, &b) in self.rest().iter().enumerate() {
            let Some(d) = (b as char).to_digit(16) else {
                return Err(ParseError::new(ErrorKind::InvalidHexDigit, digits_start + i));
            };
            if count < digits.len() {
                digits[count] = d as u8;
            }
            count += 1;
        }
        self.pos = self.end;
        let [r, g, b] = match count {
            3 => [digits[0] * 17, digits[1] * 17, digits[2] * 17],
            6 => [
                digits[0] * 16 + digits[1],
                digits[2] * 16 + digits[3],
                digits[4] * 16 + digits[5],
            ],
            _ => return Err(ParseError::new(ErrorKind::InvalidHexLength, digits_start)),
        };
        Ok(Rgb { r, g, b })
    }

    /// Parses `(r, g, b)` after the `rgb` keyword.
    fn rgb_function(&mut self) -> Result<Rgb, ParseError> {
        self.expect(b'(', ErrorKind::ExpectedOpenParen)?;
        let r = self.component()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let g = self.component()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let b = self.component()?;
        self.expect(b')', ErrorKind::ExpectedCloseParen)?;
        Ok(Rgb { r, g, b })
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8, kind: ErrorKind) -> Result<(), ParseError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(kind))
        }
    }

    /// Parses one decimal component, including the spaces around it.
    fn component(&mut self) -> Result<u8, ParseError> {
        self.skip_spaces();
        let number_start = self.pos;
        let mut value: u32 = 0;
        while let Some(b) = self.peek().filter(u8::is_ascii_digit) {
            value = value.saturating_mul(10).saturating_add(u32::from(b - b'0'));
            self.pos += 1;
        }
        if self.pos == number_start {
            return Err(self.error(ErrorKind::ExpectedNumber));
        }
        let value = u8::try_from(value)
            .map_err(|_| ParseError::new(ErrorKind::ValueOutOfRange, number_start))?;
        self.skip_spaces();
        Ok(value)
    }
}
