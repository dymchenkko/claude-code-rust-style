//! The color string parser.

use std::str::FromStr;

use crate::error::{ErrorKind, ParseColorError};
use crate::rgb::Rgb;

/// Supported color names, in lowercase.
const NAMED_COLORS: [(&str, Rgb); 5] = [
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

/// Parses a color string into an [`Rgb`].
///
/// See the [crate documentation](crate) for the accepted forms.
///
/// # Errors
///
/// Returns a [`ParseColorError`] if `input` is not a valid color. Its
/// [`offset`](ParseColorError::offset) is the byte offset in `input` where
/// the problem starts, and its [`kind`](ParseColorError::kind) says what the
/// problem is.
///
/// # Examples
///
/// ```
/// use colorparse::{ErrorKind, Rgb, parse_color};
///
/// let orange = Rgb { r: 255, g: 136, b: 0 };
/// assert_eq!(parse_color("#F80"), Ok(orange));
/// assert_eq!(parse_color("rgb(255,136, 0)"), Ok(orange));
///
/// let err = parse_color("#ff88").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::InvalidHexLength);
/// assert_eq!(err.offset(), 0);
/// ```
pub fn parse_color(input: &str) -> Result<Rgb, ParseColorError> {
    let mut parser = Parser {
        input: input.as_bytes(),
        pos: 0,
    };
    parser.skip_spaces();
    let color = match parser.peek() {
        None => return Err(parser.error(ErrorKind::Empty)),
        Some(b'#') => parser.parse_hex()?,
        Some(c) if c.is_ascii_alphabetic() => parser.parse_word()?,
        Some(_) => return Err(parser.error(ErrorKind::UnrecognizedFormat)),
    };
    parser.skip_spaces();
    if parser.peek().is_some() {
        return Err(parser.error(ErrorKind::TrailingCharacters));
    }
    Ok(color)
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Parses a color string; equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// A cursor over the input bytes.
///
/// Every accepted character is ASCII, so the parser works on bytes. It only
/// stops on an ASCII byte or at the end of input, which keeps every reported
/// offset on a `char` boundary.
struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn error(&self, kind: ErrorKind) -> ParseColorError {
        ParseColorError::new(self.pos, kind)
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    /// Advances past ASCII alphanumeric bytes and returns them.
    fn take_alphanumeric(&mut self) -> &[u8] {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        &self.input[start..self.pos]
    }

    /// Parses `#rgb` or `#rrggbb`, starting at the `#`.
    fn parse_hex(&mut self) -> Result<Rgb, ParseColorError> {
        let hash_pos = self.pos;
        self.pos += 1;
        let digits_start = self.pos;
        let digits = self.take_alphanumeric();
        let mut values = [0u8; 6];
        for (i, &digit) in digits.iter().enumerate() {
            let Some(value) = hex_value(digit) else {
                return Err(ParseColorError::new(
                    digits_start + i,
                    ErrorKind::InvalidHexDigit,
                ));
            };
            if let Some(slot) = values.get_mut(i) {
                *slot = value;
            }
        }
        match digits.len() {
            3 => Ok(Rgb {
                r: values[0] * 0x11,
                g: values[1] * 0x11,
                b: values[2] * 0x11,
            }),
            6 => Ok(Rgb {
                r: values[0] << 4 | values[1],
                g: values[2] << 4 | values[3],
                b: values[4] << 4 | values[5],
            }),
            _ => {
                Err(ParseColorError::new(hash_pos, ErrorKind::InvalidHexLength))
            }
        }
    }

    /// Parses a color name or `rgb(r, g, b)`.
    fn parse_word(&mut self) -> Result<Rgb, ParseColorError> {
        let start = self.pos;
        let word = self.take_alphanumeric();
        if word.eq_ignore_ascii_case(b"rgb") {
            return self.parse_rgb_args();
        }
        NAMED_COLORS
            .iter()
            .find(|(name, _)| word.eq_ignore_ascii_case(name.as_bytes()))
            .map(|&(_, color)| color)
            .ok_or_else(|| ParseColorError::new(start, ErrorKind::UnknownName))
    }

    /// Parses `(r, g, b)`, starting right after `rgb`.
    fn parse_rgb_args(&mut self) -> Result<Rgb, ParseColorError> {
        self.expect(b'(', ErrorKind::ExpectedOpenParen)?;
        let r = self.parse_component()?;
        self.expect_after_spaces(b',', ErrorKind::ExpectedComma)?;
        let g = self.parse_component()?;
        self.expect_after_spaces(b',', ErrorKind::ExpectedComma)?;
        let b = self.parse_component()?;
        self.expect_after_spaces(b')', ErrorKind::ExpectedCloseParen)?;
        Ok(Rgb { r, g, b })
    }

    fn expect(
        &mut self,
        expected: u8,
        kind: ErrorKind,
    ) -> Result<(), ParseColorError> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(kind))
        }
    }

    fn expect_after_spaces(
        &mut self,
        expected: u8,
        kind: ErrorKind,
    ) -> Result<(), ParseColorError> {
        self.skip_spaces();
        self.expect(expected, kind)
    }

    /// Parses a decimal integer from 0 to 255, skipping leading spaces.
    fn parse_component(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(c) = self.peek().filter(u8::is_ascii_digit) {
            value =
                value.saturating_mul(10).saturating_add(u32::from(c - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error(ErrorKind::ExpectedNumber));
        }
        u8::try_from(value).map_err(|_| {
            ParseColorError::new(start, ErrorKind::ValueOutOfRange)
        })
    }
}

/// Returns the value of an ASCII hex digit, or `None` for any other byte.
fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}
