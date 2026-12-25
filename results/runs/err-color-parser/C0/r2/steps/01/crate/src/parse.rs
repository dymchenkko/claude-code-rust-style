use crate::{ErrorKind, ParseColorError, Rgb};

/// Parses a color string.
///
/// Accepted forms (leading and trailing spaces are ignored; hex digits and
/// names are case-insensitive):
///
/// - `#rgb`: each digit is doubled, so `#f80` is `(255, 136, 0)`.
/// - `#rrggbb`, for example `#ff8800`.
/// - `rgb(r, g, b)` with three decimal integers from 0 to 255 and optional
///   spaces around the numbers and commas, for example `rgb(255, 136, 0)`.
/// - The names `black`, `white`, `red`, `green` (`(0, 128, 0)`) and `blue`.
///
/// Only the space character (U+0020) counts as a space.
///
/// # Errors
///
/// Returns a [`ParseColorError`] carrying the [`ErrorKind`] and the byte
/// offset into `input` where the problem starts.
pub fn parse_color(input: &str) -> Result<Rgb, ParseColorError> {
    let bytes = input.as_bytes();
    let mut start = 0;
    while start < bytes.len() && bytes[start] == b' ' {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && bytes[end - 1] == b' ' {
        end -= 1;
    }
    if start == end {
        return Err(ParseColorError::new(ErrorKind::Empty, input.len()));
    }
    let mut p = Parser {
        bytes,
        pos: start,
        end,
    };
    match bytes[start] {
        b'#' => p.hex(),
        c if c.is_ascii_alphabetic() => p.word(),
        _ => Err(p.err(ErrorKind::UnexpectedCharacter)),
    }
}

/// Cursor over `bytes[..end]` (input with trailing spaces removed).
/// Offsets reported in errors index the original input.
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    end: usize,
}

impl Parser<'_> {
    fn err(&self, kind: ErrorKind) -> ParseColorError {
        ParseColorError::new(kind, self.pos)
    }

    fn peek(&self) -> Option<u8> {
        (self.pos < self.end).then(|| self.bytes[self.pos])
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn hex(&mut self) -> Result<Rgb, ParseColorError> {
        let hash = self.pos;
        self.pos += 1;
        let mut digits = [0u8; 6];
        let mut n = 0;
        while let Some(c) = self.peek() {
            let d = hex_value(c).ok_or_else(|| self.err(ErrorKind::InvalidHexDigit))?;
            if n < digits.len() {
                digits[n] = d;
            }
            n += 1;
            self.pos += 1;
        }
        let rgb = match n {
            3 => Rgb {
                r: digits[0] * 17,
                g: digits[1] * 17,
                b: digits[2] * 17,
            },
            6 => Rgb {
                r: digits[0] * 16 + digits[1],
                g: digits[2] * 16 + digits[3],
                b: digits[4] * 16 + digits[5],
            },
            _ => return Err(ParseColorError::new(ErrorKind::InvalidHexLength, hash)),
        };
        Ok(rgb)
    }

    fn word(&mut self) -> Result<Rgb, ParseColorError> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let word = &self.bytes[start..self.pos];
        if word.eq_ignore_ascii_case(b"rgb") {
            return self.rgb_function();
        }
        let rgb = match named(word) {
            Some(rgb) => rgb,
            None => return Err(ParseColorError::new(ErrorKind::UnknownName, start)),
        };
        if self.pos != self.end {
            return Err(self.err(ErrorKind::TrailingCharacters));
        }
        Ok(rgb)
    }

    /// Parses `(r, g, b)` after the `rgb` keyword.
    fn rgb_function(&mut self) -> Result<Rgb, ParseColorError> {
        if self.peek() != Some(b'(') {
            return Err(self.err(ErrorKind::ExpectedOpenParen));
        }
        self.pos += 1;
        let r = self.number()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let g = self.number()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let b = self.number()?;
        self.expect(b')', ErrorKind::ExpectedCloseParen)?;
        if self.pos != self.end {
            return Err(self.err(ErrorKind::TrailingCharacters));
        }
        Ok(Rgb { r, g, b })
    }

    fn expect(&mut self, c: u8, kind: ErrorKind) -> Result<(), ParseColorError> {
        self.skip_spaces();
        if self.peek() != Some(c) {
            return Err(self.err(kind));
        }
        self.pos += 1;
        Ok(())
    }

    /// Parses a decimal integer in 0..=255, skipping spaces before it.
    fn number(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(c) = self.peek().filter(u8::is_ascii_digit) {
            value = value.saturating_mul(10).saturating_add(u32::from(c - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.err(ErrorKind::ExpectedNumber));
        }
        u8::try_from(value).map_err(|_| ParseColorError::new(ErrorKind::ValueOutOfRange, start))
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

fn named(word: &[u8]) -> Option<Rgb> {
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
        .map(|&(_, rgb)| rgb)
}
