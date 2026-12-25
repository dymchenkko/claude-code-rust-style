use std::str::FromStr;

use crate::error::{ErrorKind, ParseError};
use crate::rgb::Rgb;

/// Recognized color names, matched case-insensitively.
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
/// Leading and trailing spaces (U+0020 only) are ignored. Hex digits, the
/// `rgb` prefix and color names are case-insensitive. Inside `rgb(...)`,
/// spaces are allowed around the numbers and commas.
///
/// Accepted forms:
///
/// - `#rgb`: each hex digit is doubled, so `#f80` is `(255, 136, 0)`.
/// - `#rrggbb`: two hex digits per channel.
/// - `rgb(r, g, b)`: three decimal integers from 0 to 255.
/// - The names `black`, `white`, `red`, `green` (0, 128, 0) and `blue`.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, Rgb};
///
/// # fn main() -> Result<(), colorparse::ParseError> {
/// assert_eq!(parse_color("#F80")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color(" rgb( 255 ,136,0 ) ")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] carrying the byte offset into `text` where the
/// problem starts and its kind:
///
/// - empty or all-space input ([`ParseError::is_empty`]),
/// - an unrecognized name or prefix ([`ParseError::is_unknown_format`]),
/// - a non-hex character after `#` ([`ParseError::is_invalid_hex_digit`]),
/// - a hex digit count other than 3 or 6 ([`ParseError::is_hex_length`]),
/// - a missing or non-decimal component ([`ParseError::is_expected_number`]),
/// - a component above 255 ([`ParseError::is_out_of_range`]),
/// - a missing `,` ([`ParseError::is_expected_comma`]),
/// - a missing `)` ([`ParseError::is_missing_paren`]),
/// - text after a complete color ([`ParseError::is_trailing_input`]).
pub fn parse_color(text: impl AsRef<str>) -> Result<Rgb, ParseError> {
    let text = text.as_ref();
    let bytes = text.as_bytes();

    let start = bytes.iter().position(|&b| b != b' ').unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|&b| b != b' ')
        .map_or(start, |i| i + 1);
    if start == end {
        return Err(ParseError::new(ErrorKind::Empty, text.len()));
    }

    let mut cursor = Cursor {
        bytes,
        pos: start,
        end,
    };
    match bytes[start] {
        b'#' => parse_hex(&mut cursor),
        _ if cursor.eat_ignore_case(b"rgb(") => parse_rgb(&mut cursor),
        _ => parse_name(&text[start..end], start),
    }
}

impl FromStr for Rgb {
    type Err = ParseError;

    /// Parses a color string; see [`parse_color`] for the accepted forms.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// Byte position within the trimmed region `..end` of the original input.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    end: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        (self.pos < self.end).then(|| self.bytes[self.pos])
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.pos += 1;
        }
        found
    }

    fn eat_ignore_case(&mut self, prefix: &[u8]) -> bool {
        let rest = &self.bytes[self.pos..self.end];
        let found = rest.len() >= prefix.len() && rest[..prefix.len()].eq_ignore_ascii_case(prefix);
        if found {
            self.pos += prefix.len();
        }
        found
    }

    fn skip_spaces(&mut self) {
        while self.eat(b' ') {}
    }

    fn error(&self, kind: ErrorKind) -> ParseError {
        ParseError::new(kind, self.pos)
    }
}

fn parse_hex(cursor: &mut Cursor<'_>) -> Result<Rgb, ParseError> {
    let hash = cursor.pos;
    cursor.pos += 1;

    // At most 6 digits are ever needed; anything beyond is a length error,
    // but first report any non-hex character, which is the more precise problem.
    let mut digits = [0_u8; 6];
    let mut count = 0;
    while let Some(byte) = cursor.peek() {
        let digit = hex_value(byte).ok_or_else(|| cursor.error(ErrorKind::InvalidHexDigit))?;
        if let Some(slot) = digits.get_mut(count) {
            *slot = digit;
        }
        count += 1;
        cursor.pos += 1;
    }

    match count {
        3 => Ok(Rgb {
            r: digits[0] * 0x11,
            g: digits[1] * 0x11,
            b: digits[2] * 0x11,
        }),
        6 => Ok(Rgb {
            r: digits[0] << 4 | digits[1],
            g: digits[2] << 4 | digits[3],
            b: digits[4] << 4 | digits[5],
        }),
        _ => Err(ParseError::new(ErrorKind::HexLength, hash)),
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

fn parse_rgb(cursor: &mut Cursor<'_>) -> Result<Rgb, ParseError> {
    let r = parse_component(cursor)?;
    expect(cursor, b',', ErrorKind::ExpectedComma)?;
    let g = parse_component(cursor)?;
    expect(cursor, b',', ErrorKind::ExpectedComma)?;
    let b = parse_component(cursor)?;
    expect(cursor, b')', ErrorKind::MissingParen)?;

    // Point at the extra text itself rather than the spaces before it.
    cursor.skip_spaces();
    if cursor.peek().is_some() {
        return Err(cursor.error(ErrorKind::TrailingInput));
    }
    Ok(Rgb { r, g, b })
}

/// Parses one decimal component, including the spaces around it.
fn parse_component(cursor: &mut Cursor<'_>) -> Result<u8, ParseError> {
    cursor.skip_spaces();
    let start = cursor.pos;

    // Saturate so arbitrarily long digit runs cannot overflow; any value
    // above 255 is rejected regardless of its exact magnitude.
    let mut value: u16 = 0;
    while let Some(byte @ b'0'..=b'9') = cursor.peek() {
        value = value
            .saturating_mul(10)
            .saturating_add(u16::from(byte - b'0'));
        cursor.pos += 1;
    }

    if cursor.pos == start {
        return Err(cursor.error(ErrorKind::ExpectedNumber));
    }
    let Ok(value) = u8::try_from(value) else {
        return Err(ParseError::new(ErrorKind::OutOfRange, start));
    };
    cursor.skip_spaces();
    Ok(value)
}

fn expect(cursor: &mut Cursor<'_>, byte: u8, kind: ErrorKind) -> Result<(), ParseError> {
    if cursor.eat(byte) {
        Ok(())
    } else {
        Err(cursor.error(kind))
    }
}

fn parse_name(name: &str, offset: usize) -> Result<Rgb, ParseError> {
    NAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|&(_, color)| color)
        .ok_or_else(|| ParseError::new(ErrorKind::UnknownFormat, offset))
}
