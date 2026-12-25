use std::str::FromStr;

use crate::{ErrorKind, ParseColorError, Rgb};

/// Parses a color string into an [`Rgb`].
///
/// Accepted forms (leading and trailing spaces are ignored):
///
/// - `#rgb`: each hex digit is doubled, so `#f80` is `(255, 136, 0)`.
/// - `#rrggbb`, for example `#ff8800`.
/// - `rgb(r, g, b)` with three decimal integers from 0 to 255 and optional
///   spaces around the numbers and commas, for example `rgb(255, 136, 0)`.
///   No space is allowed between `rgb` and `(`.
/// - The names `black`, `white`, `red`, `green` (0, 128, 0) and `blue`.
///
/// Hex digits, color names and the `rgb` keyword are case-insensitive.
/// Only the space character (U+0020) counts as a space.
///
/// # Errors
///
/// Returns a [`ParseColorError`] giving the byte offset into `text` where the
/// problem starts and its [`ErrorKind`].
pub fn parse_color(text: &str) -> Result<Rgb, ParseColorError> {
    let start = text.len() - text.trim_start_matches(' ').len();
    let end = text.trim_end_matches(' ').len();
    if start >= end {
        return Err(ParseColorError::new(text.len(), ErrorKind::Empty));
    }
    let mut p = Parser {
        src: text.as_bytes(),
        pos: start,
        end,
    };
    let color = p.color()?;
    if p.pos < p.end {
        return Err(p.err(ErrorKind::TrailingChars));
    }
    Ok(color)
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// Byte cursor over `src[..end]`. All offsets are into the original input.
/// The parser only ever stops on ASCII bytes or at the start of a token, so
/// offsets are always on `char` boundaries.
struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    end: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        (self.pos < self.end).then(|| self.src[self.pos])
    }

    fn err(&self, kind: ErrorKind) -> ParseColorError {
        ParseColorError::new(self.pos, kind)
    }

    fn color(&mut self) -> Result<Rgb, ParseColorError> {
        match self.peek() {
            Some(b'#') => {
                self.pos += 1;
                self.hex()
            }
            Some(c) if c.is_ascii_alphabetic() => self.word(),
            _ => Err(self.err(ErrorKind::UnexpectedChar)),
        }
    }

    fn hex(&mut self) -> Result<Rgb, ParseColorError> {
        // Hex is always the whole remaining (trimmed) text.
        let digits_start = self.pos;
        let mut digits = [0u8; 6];
        let mut count = 0;
        while let Some(c) = self.peek() {
            let Some(d) = hex_value(c) else {
                return Err(self.err(ErrorKind::InvalidHexDigit));
            };
            if count < digits.len() {
                digits[count] = d;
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
                return Err(ParseColorError::new(
                    digits_start,
                    ErrorKind::InvalidHexLength,
                ));
            }
        };
        Ok(Rgb { r, g, b })
    }

    fn word(&mut self) -> Result<Rgb, ParseColorError> {
        let word_start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let word = &self.src[word_start..self.pos];
        if word.eq_ignore_ascii_case(b"rgb") {
            return self.rgb_args();
        }
        const NAMES: [(&[u8], Rgb); 5] = [
            (b"black", Rgb { r: 0, g: 0, b: 0 }),
            (
                b"white",
                Rgb {
                    r: 255,
                    g: 255,
                    b: 255,
                },
            ),
            (b"red", Rgb { r: 255, g: 0, b: 0 }),
            (b"green", Rgb { r: 0, g: 128, b: 0 }),
            (b"blue", Rgb { r: 0, g: 0, b: 255 }),
        ];
        NAMES
            .iter()
            .find(|(name, _)| word.eq_ignore_ascii_case(name))
            .map(|&(_, color)| color)
            .ok_or_else(|| ParseColorError::new(word_start, ErrorKind::UnknownName))
    }

    fn rgb_args(&mut self) -> Result<Rgb, ParseColorError> {
        self.expect(b'(', ErrorKind::ExpectedOpenParen)?;
        let r = self.number()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let g = self.number()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let b = self.number()?;
        self.skip_spaces();
        self.expect(b')', ErrorKind::ExpectedCloseParen)?;
        Ok(Rgb { r, g, b })
    }

    fn expect(&mut self, byte: u8, kind: ErrorKind) -> Result<(), ParseColorError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(kind))
        }
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    /// Parses `spaces digits spaces`, leaving the cursor after trailing spaces.
    fn number(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let num_start = self.pos;
        let mut value: u32 = 0;
        while let Some(c) = self.peek().filter(u8::is_ascii_digit) {
            value = (value * 10 + u32::from(c - b'0')).min(256);
            self.pos += 1;
        }
        if self.pos == num_start {
            return Err(self.err(ErrorKind::ExpectedNumber));
        }
        let value = u8::try_from(value)
            .map_err(|_| ParseColorError::new(num_start, ErrorKind::OutOfRange))?;
        self.skip_spaces();
        Ok(value)
    }
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}
