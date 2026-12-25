use std::str::FromStr;

use crate::error::{ErrorKind, ParseError};
use crate::rgb::Rgb;

/// Recognized color names and their values.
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
/// Leading and trailing ASCII spaces (`' '`) are ignored. Hex digits, color
/// names and the `rgb` keyword are case-insensitive. The accepted forms are:
///
/// - `#rgb`: three hex digits, each doubled, so `#f80` is `(255, 136, 0)`.
/// - `#rrggbb`: six hex digits.
/// - `rgb(r, g, b)`: three decimal integers from 0 to 255. Spaces are allowed
///   around the numbers and commas, but not between `rgb` and `(`.
/// - The names `black`, `white`, `red`, `green` (`(0, 128, 0)`) and `blue`.
///
/// # Errors
///
/// Returns a [`ParseError`] if `text` is not one of the forms above. The
/// error's [`kind`](ParseError::kind) says what is wrong and its
/// [`offset`](ParseError::offset) gives the byte position in `text` where the
/// problem starts. See [`ErrorKind`] for the possible problems.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ErrorKind, Rgb};
///
/// assert_eq!(parse_color(" #F80 ")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color("rgb(255, 136, 0)")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
///
/// let err = parse_color("#ff88").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::HexLength);
/// # Ok::<(), colorparse::ParseError>(())
/// ```
pub fn parse_color(text: impl AsRef<str>) -> Result<Rgb, ParseError> {
    let text = text.as_ref();
    let start = text.len() - text.trim_start_matches(' ').len();
    let end = text.trim_end_matches(' ').len();
    if start >= end {
        return Err(ParseError::new(ErrorKind::Empty, text.len()));
    }
    let body = &text[start..end];

    if let Some(digits) = body.strip_prefix('#') {
        return parse_hex(digits, start + 1);
    }
    if let Some(&(_, rgb)) = NAMES
        .iter()
        .find(|(name, _)| body.eq_ignore_ascii_case(name))
    {
        return Ok(rgb);
    }
    if body
        .get(..3)
        .is_some_and(|kw| kw.eq_ignore_ascii_case("rgb"))
    {
        return Cursor {
            text,
            pos: start + 3,
            end,
        }
        .parse_function();
    }
    Err(ParseError::new(ErrorKind::UnknownFormat, start))
}

impl FromStr for Rgb {
    type Err = ParseError;

    /// Parses a color string; equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// Parses the hex digits following `#`; `offset` is the position of `digits` in the input.
fn parse_hex(digits: &str, offset: usize) -> Result<Rgb, ParseError> {
    if let Some((i, _)) = digits.char_indices().find(|(_, c)| !c.is_ascii_hexdigit()) {
        return Err(ParseError::new(ErrorKind::InvalidHexDigit, offset + i));
    }
    // All characters are ASCII hex digits, so each byte is one digit.
    let nibble = |i: usize| hex_value(digits.as_bytes()[i]);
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
        _ => Err(ParseError::new(ErrorKind::HexLength, offset)),
    }
}

/// Converts an ASCII hex digit to its value.
fn hex_value(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        b'A'..=b'F' => digit - b'A' + 10,
        _ => unreachable!("caller validated hex digit, got byte {digit:#04x}"),
    }
}

/// Scans the `(r, g, b)` part of an `rgb(...)` color.
///
/// Positions are byte offsets into the full input so errors can report them directly.
struct Cursor<'a> {
    text: &'a str,
    pos: usize,
    /// End of the input with trailing spaces removed.
    end: usize,
}

impl Cursor<'_> {
    fn parse_function(mut self) -> Result<Rgb, ParseError> {
        self.expect(b'(', ErrorKind::ExpectedOpenParen)?;
        let r = self.channel()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let g = self.channel()?;
        self.expect(b',', ErrorKind::ExpectedComma)?;
        let b = self.channel()?;
        self.expect(b')', ErrorKind::ExpectedCloseParen)?;
        self.skip_spaces();
        if self.pos < self.end {
            return Err(self.error(ErrorKind::TrailingInput));
        }
        Ok(Rgb { r, g, b })
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes()[..self.end].get(self.pos).copied()
    }

    fn error(&self, kind: ErrorKind) -> ParseError {
        ParseError::new(kind, self.pos)
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    /// Consumes `byte`, which must come next, or fails with `kind`.
    fn expect(&mut self, byte: u8, kind: ErrorKind) -> Result<(), ParseError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(kind))
        }
    }

    /// Parses one decimal channel value, including surrounding spaces.
    fn channel(&mut self) -> Result<u8, ParseError> {
        self.skip_spaces();
        let start = self.pos;
        // u32 cannot overflow: the value saturates long before reaching it.
        let mut value: u32 = 0;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            value = (value * 10 + u32::from(digit - b'0')).min(256);
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error(ErrorKind::ExpectedNumber));
        }
        let Ok(channel) = u8::try_from(value) else {
            return Err(ParseError::new(ErrorKind::OutOfRange, start));
        };
        self.skip_spaces();
        Ok(channel)
    }
}
