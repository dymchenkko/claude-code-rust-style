//! The color string parser.

use std::str::FromStr;

use crate::{ParseColorError, ParseColorErrorKind as Kind, Rgb};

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

/// Parses a color string into an [`Rgb`] value.
///
/// See the [crate documentation](crate) for the accepted forms. Leading and
/// trailing ASCII whitespace is ignored, as is whitespace around the numbers
/// and commas of `rgb(...)`.
///
/// # Errors
///
/// Returns a [`ParseColorError`] if `text` is not one of the accepted forms,
/// for example when a value is above 255, the number of hex digits is wrong,
/// or a parenthesis is missing. The error's
/// [`offset`](ParseColorError::offset) is a byte offset into `text` itself.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ParseColorErrorKind, Rgb};
///
/// let orange = Rgb { r: 255, g: 136, b: 0 };
/// assert_eq!(parse_color("#FF8800")?, orange);
/// assert_eq!(parse_color("  rgb( 255 ,136, 0 ) ")?, orange);
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
///
/// let err = parse_color("rgb(1, 2, 3").unwrap_err();
/// assert_eq!(err.kind(), ParseColorErrorKind::MissingCloseParen);
/// assert_eq!(err.offset(), 11);
/// # Ok::<(), colorparse::ParseColorError>(())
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

/// A cursor over the bytes of the input.
///
/// Only ASCII bytes are ever matched, so every position the parser stops at
/// is a `char` boundary.
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    /// End of the input once trailing whitespace is removed.
    end: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let end = text
            .trim_end_matches(|c: char| c.is_ascii_whitespace())
            .len();
        Self { bytes, pos: 0, end }
    }

    fn parse(mut self) -> Result<Rgb, ParseColorError> {
        self.skip_whitespace();
        match self.peek() {
            None => Err(err(Kind::Empty, self.bytes.len())),
            Some(b'#') => self.parse_hex(),
            Some(_) => self.parse_word(),
        }
    }

    fn peek(&self) -> Option<u8> {
        (self.pos < self.end).then(|| self.bytes[self.pos])
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn finish(&mut self, color: Rgb) -> Result<Rgb, ParseColorError> {
        self.skip_whitespace();
        if self.pos == self.end {
            Ok(color)
        } else {
            Err(err(Kind::TrailingInput, self.pos))
        }
    }

    fn parse_hex(&mut self) -> Result<Rgb, ParseColorError> {
        let hash = self.pos;
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if !b.is_ascii_hexdigit() {
                return Err(err(Kind::InvalidHexDigit, self.pos));
            }
            self.pos += 1;
        }
        let pair = |hi: u8, lo: u8| hex_value(hi) << 4 | hex_value(lo);
        match self.bytes[start..self.pos] {
            [r, g, b] => Ok(Rgb {
                r: pair(r, r),
                g: pair(g, g),
                b: pair(b, b),
            }),
            [r1, r2, g1, g2, b1, b2] => Ok(Rgb {
                r: pair(r1, r2),
                g: pair(g1, g2),
                b: pair(b1, b2),
            }),
            _ => Err(err(Kind::InvalidHexLength, hash)),
        }
    }

    fn parse_word(&mut self) -> Result<Rgb, ParseColorError> {
        let start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let word = &self.bytes[start..self.pos];
        if word.eq_ignore_ascii_case(b"rgb") {
            return self.parse_rgb_function();
        }
        match NAMED_COLORS
            .iter()
            .find(|(name, _)| word.eq_ignore_ascii_case(name.as_bytes()))
        {
            Some(&(_, color)) => self.finish(color),
            None => Err(err(Kind::UnknownFormat, start)),
        }
    }

    /// Parses `(r, g, b)`; the cursor is just after `rgb`.
    fn parse_rgb_function(&mut self) -> Result<Rgb, ParseColorError> {
        self.expect(b'(', Kind::MissingOpenParen)?;
        self.skip_whitespace();
        let r = self.parse_channel()?;
        self.skip_whitespace();
        self.expect(b',', Kind::ExpectedComma)?;
        self.skip_whitespace();
        let g = self.parse_channel()?;
        self.skip_whitespace();
        self.expect(b',', Kind::ExpectedComma)?;
        self.skip_whitespace();
        let b = self.parse_channel()?;
        self.skip_whitespace();
        self.expect(b')', Kind::MissingCloseParen)?;
        self.finish(Rgb { r, g, b })
    }

    fn expect(&mut self, byte: u8, kind: Kind) -> Result<(), ParseColorError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(err(kind, self.pos))
        }
    }

    fn parse_channel(&mut self) -> Result<u8, ParseColorError> {
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b) = self.peek().filter(u8::is_ascii_digit) {
            // Saturate so arbitrarily long digit strings cannot overflow.
            value = value.saturating_mul(10).saturating_add(u32::from(b - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(err(Kind::ExpectedNumber, start));
        }
        u8::try_from(value).map_err(|_| err(Kind::NumberOutOfRange, start))
    }
}

const fn err(kind: Kind, offset: usize) -> ParseColorError {
    ParseColorError::new(kind, offset)
}

/// Converts an ASCII hex digit to its value; the caller has validated `b`.
fn hex_value(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => unreachable!("validated hex digit"),
    }
}
