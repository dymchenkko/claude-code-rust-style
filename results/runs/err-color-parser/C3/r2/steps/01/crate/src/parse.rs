use std::str::FromStr;

use crate::Rgb;
use crate::error::{ErrorKind, ParseError};

/// Named colors accepted by [`parse_color`], matched case-insensitively.
const NAMES: [(&str, Rgb); 5] = [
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
    // CSS defines `green` as half intensity; full intensity is `lime`.
    ("green", Rgb { r: 0, g: 128, b: 0 }),
    ("blue", Rgb { r: 0, g: 0, b: 255 }),
];

/// Parses a color string such as `#f80`, `#ff8800`, `rgb(255, 136, 0)` or `red`.
///
/// Leading and trailing ASCII whitespace is ignored. Hex digits, color names
/// and the `rgb` keyword are case-insensitive. See the [crate docs](crate)
/// for the full grammar.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, Rgb};
///
/// # fn main() -> Result<(), colorparse::ParseError> {
/// assert_eq!(parse_color("#f80")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color(" rgb(255,136, 0) ")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] if `text` is not a valid color. The error tells
/// where in `text` the problem starts ([`ParseError::offset`]) and what kind
/// of problem it is: empty input, unknown name, invalid hex digit, wrong
/// number of hex digits, channel value above 255, missing parenthesis, or
/// another unexpected character.
pub fn parse_color(text: impl AsRef<str>) -> Result<Rgb, ParseError> {
    Parser::new(text.as_ref()).parse()
}

impl FromStr for Rgb {
    type Err = ParseError;

    /// Parses a color string; identical to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// Cursor over the input bytes. All offsets refer to the original input.
struct Parser<'a> {
    bytes: &'a [u8],
    /// Current position.
    pos: usize,
    /// End of the input with trailing whitespace removed.
    end: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let end = text
            .trim_end_matches(|c: char| c.is_ascii_whitespace())
            .len();
        let pos = end
            - text[..end]
                .trim_start_matches(|c: char| c.is_ascii_whitespace())
                .len();
        Self { bytes, pos, end }
    }

    fn peek(&self) -> Option<u8> {
        (self.pos < self.end).then(|| self.bytes[self.pos])
    }

    fn error(&self, kind: ErrorKind) -> ParseError {
        ParseError::new(kind, self.pos)
    }

    fn parse(mut self) -> Result<Rgb, ParseError> {
        match self.peek() {
            None => Err(self.error(ErrorKind::Empty)),
            Some(b'#') => self.hex(),
            Some(c) if c.is_ascii_alphabetic() => self.word(),
            Some(_) => Err(self.error(ErrorKind::Unexpected)),
        }
    }

    fn hex(&mut self) -> Result<Rgb, ParseError> {
        let hash = self.pos;
        self.pos += 1;
        let start = self.pos;
        while let Some(c) = self.peek() {
            if !c.is_ascii_hexdigit() {
                return Err(self.error(ErrorKind::InvalidHexDigit));
            }
            self.pos += 1;
        }
        let digits = &self.bytes[start..self.end];
        let nibble = |i: usize| hex_value(digits[i]);
        match digits.len() {
            3 => Ok(Rgb {
                r: nibble(0) * 0x11,
                g: nibble(1) * 0x11,
                b: nibble(2) * 0x11,
            }),
            6 => Ok(Rgb {
                r: nibble(0) << 4 | nibble(1),
                g: nibble(2) << 4 | nibble(3),
                b: nibble(4) << 4 | nibble(5),
            }),
            _ => Err(ParseError::new(ErrorKind::HexLength, hash)),
        }
    }

    fn word(&mut self) -> Result<Rgb, ParseError> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let word = &self.bytes[start..self.pos];

        if word.eq_ignore_ascii_case(b"rgb") {
            return self.rgb_args();
        }
        let Some(&(_, color)) = NAMES
            .iter()
            .find(|(name, _)| word.eq_ignore_ascii_case(name.as_bytes()))
        else {
            return Err(ParseError::new(ErrorKind::UnknownName, start));
        };
        self.finish()?;
        Ok(color)
    }

    /// Parses `(r, g, b)` following the `rgb` keyword.
    fn rgb_args(&mut self) -> Result<Rgb, ParseError> {
        self.expect(b'(', ErrorKind::MissingParen)?;
        let r = self.channel()?;
        self.expect(b',', ErrorKind::Unexpected)?;
        let g = self.channel()?;
        self.expect(b',', ErrorKind::Unexpected)?;
        let b = self.channel()?;
        self.expect(b')', ErrorKind::MissingParen)?;
        self.finish()?;
        Ok(Rgb { r, g, b })
    }

    /// Parses one decimal channel value, with optional surrounding spaces.
    fn channel(&mut self) -> Result<u8, ParseError> {
        self.skip_spaces();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(c) = self.peek().filter(u8::is_ascii_digit) {
            // Saturate so arbitrarily long digit runs still report out-of-range.
            value = value.saturating_mul(10).saturating_add(u32::from(c - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error(ErrorKind::Unexpected));
        }
        let value = u8::try_from(value)
            .map_err(|_too_large| ParseError::new(ErrorKind::OutOfRange, start))?;
        self.skip_spaces();
        Ok(value)
    }

    fn expect(&mut self, byte: u8, kind: ErrorKind) -> Result<(), ParseError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(kind))
        }
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    /// Fails if anything other than (already trimmed) trailing whitespace remains.
    fn finish(&self) -> Result<(), ParseError> {
        match self.peek() {
            None => Ok(()),
            Some(_) => Err(self.error(ErrorKind::Unexpected)),
        }
    }
}

/// Value of an ASCII hex digit; the caller has already validated `c`.
fn hex_value(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => unreachable!("hex_value called with non-hex byte {c:#04x}"),
    }
}
