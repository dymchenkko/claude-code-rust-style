use std::str::FromStr;

use crate::Rgb;
use crate::error::{ErrorKind, ParseColorError};

/// Named colors, matched case-insensitively.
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
    ("green", Rgb { r: 0, g: 128, b: 0 }),
    ("blue", Rgb { r: 0, g: 0, b: 255 }),
];

/// Parses a color string into an [`Rgb`] value.
///
/// See the [crate documentation](crate) for the accepted forms.
///
/// # Errors
///
/// Returns a [`ParseColorError`] if `text` is not a valid color. The error reports the
/// byte offset in `text` where the problem starts and what kind of problem it is.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, Rgb};
///
/// let orange = Rgb { r: 255, g: 136, b: 0 };
/// assert_eq!(parse_color("#f80")?, orange);
/// assert_eq!(parse_color("  #FF8800 ")?, orange);
/// assert_eq!(parse_color("rgb( 255 , 136 , 0 )")?, orange);
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
///
/// let err = parse_color("rgb(1, 2, 3").unwrap_err();
/// assert!(err.is_missing_parenthesis());
/// assert_eq!(err.offset(), 11);
/// # Ok::<(), colorparse::ParseColorError>(())
/// ```
pub fn parse_color(text: &str) -> Result<Rgb, ParseColorError> {
    Parser::new(text).parse()
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Same as [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// A cursor over the input bytes. Offsets are byte offsets into the original text.
///
/// The parser only ever advances past ASCII bytes, so every offset it reports lies on a
/// `char` boundary.
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    /// End of the input once trailing spaces are removed.
    end: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let end = bytes.len() - bytes.iter().rev().take_while(|&&b| b == b' ').count();
        Self { bytes, pos: 0, end }
    }

    fn peek(&self) -> Option<u8> {
        if self.pos < self.end {
            self.bytes.get(self.pos).copied()
        } else {
            None
        }
    }

    /// The not-yet-consumed part of the trimmed input.
    fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.pos..self.end).unwrap_or_default()
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn parse(mut self) -> Result<Rgb, ParseColorError> {
        self.skip_spaces();
        let start = self.pos;
        let rest = self.rest();

        if rest.is_empty() {
            return Err(ParseColorError::new(ErrorKind::Empty, self.bytes.len()));
        }
        if rest.first() == Some(&b'#') {
            return self.parse_hex();
        }
        if let Some((_, color)) = NAMES
            .iter()
            .find(|(name, _)| rest.eq_ignore_ascii_case(name.as_bytes()))
        {
            return Ok(*color);
        }
        if rest.starts_with(b"rgb") {
            return self.parse_rgb_function();
        }
        Err(ParseColorError::new(ErrorKind::UnknownFormat, start))
    }

    /// Parses `#rgb` or `#rrggbb`; the cursor is on the `#`.
    fn parse_hex(mut self) -> Result<Rgb, ParseColorError> {
        let hash = self.pos;
        self.pos += 1;

        let mut digits = [0u8; 6];
        let mut count = 0;
        while let Some(byte) = self.peek() {
            let value = hex_value(byte)
                .ok_or_else(|| ParseColorError::new(ErrorKind::InvalidHexDigit, self.pos))?;
            if let Some(slot) = digits.get_mut(count) {
                *slot = value;
            }
            count += 1;
            self.pos += 1;
        }

        let [d0, d1, d2, d3, d4, d5] = digits;
        match count {
            3 => Ok(Rgb {
                r: d0 * 17,
                g: d1 * 17,
                b: d2 * 17,
            }),
            6 => Ok(Rgb {
                r: d0 << 4 | d1,
                g: d2 << 4 | d3,
                b: d4 << 4 | d5,
            }),
            _ => Err(ParseColorError::new(ErrorKind::InvalidHexLength, hash)),
        }
    }

    /// Parses `rgb(r, g, b)`; the cursor is on the `r` of `rgb`.
    fn parse_rgb_function(mut self) -> Result<Rgb, ParseColorError> {
        self.pos += "rgb".len();
        if self.peek() != Some(b'(') {
            return Err(ParseColorError::new(
                ErrorKind::MissingParenthesis,
                self.pos,
            ));
        }
        self.pos += 1;

        let r = self.parse_component()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let g = self.parse_component()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let b = self.parse_component()?;
        self.expect(b')', ErrorKind::MissingParenthesis)?;

        self.skip_spaces();
        if self.pos < self.end {
            return Err(ParseColorError::new(
                ErrorKind::TrailingCharacters,
                self.pos,
            ));
        }
        Ok(Rgb { r, g, b })
    }

    /// Skips spaces, then consumes `byte` or fails with `kind` at the current position.
    fn expect(&mut self, byte: u8, kind: ErrorKind) -> Result<(), ParseColorError> {
        self.skip_spaces();
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(ParseColorError::new(kind, self.pos))
        }
    }

    /// Parses one decimal component in `0..=255`, surrounded by optional spaces.
    fn parse_component(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(byte @ b'0'..=b'9') = self.peek() {
            value = value
                .saturating_mul(10)
                .saturating_add(u32::from(byte - b'0'));
            self.pos += 1;
        }
        if self.pos == start {
            return Err(ParseColorError::new(ErrorKind::ExpectedNumber, start));
        }
        let component =
            u8::try_from(value).map_err(|_| ParseColorError::new(ErrorKind::OutOfRange, start))?;
        self.skip_spaces();
        Ok(component)
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
