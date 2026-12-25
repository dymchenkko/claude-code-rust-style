use std::str::FromStr;

use crate::error::{ParseColorError, ParseColorErrorKind as Kind};
use crate::rgb::Rgb;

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

/// Parses a color string into an [`Rgb`].
///
/// Accepts `#rgb`, `#rrggbb`, `rgb(r, g, b)` and the names `black`, `white`,
/// `red`, `green` and `blue`. Leading and trailing ASCII spaces are ignored;
/// hex digits and names are case-insensitive. Inside `rgb(...)`, spaces are
/// allowed around the numbers and commas.
///
/// # Errors
///
/// Returns a [`ParseColorError`] if the text is not one of the accepted
/// forms. Its [`offset`](ParseColorError::offset) is the byte offset in
/// `text` where the problem starts and its [`kind`](ParseColorError::kind)
/// says what the problem is.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ParseColorErrorKind, Rgb};
///
/// assert_eq!(parse_color(" rgb(255, 136, 0) ")?, Rgb { r: 255, g: 136, b: 0 });
/// assert_eq!(parse_color("Green")?, Rgb { r: 0, g: 128, b: 0 });
///
/// let err = parse_color("#ff88").unwrap_err();
/// assert_eq!(err.kind(), ParseColorErrorKind::InvalidHexLength);
/// # Ok::<(), colorparse::ParseColorError>(())
/// ```
pub fn parse_color(text: impl AsRef<str>) -> Result<Rgb, ParseColorError> {
    parse(text.as_ref())
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Parses a color string; see [`parse_color`] for the accepted forms.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s)
    }
}

fn parse(input: &str) -> Result<Rgb, ParseColorError> {
    let start = input.len() - input.trim_start_matches(' ').len();
    let end = input.trim_end_matches(' ').len().max(start);
    let mut cursor = Cursor {
        input,
        pos: start,
        end,
    };

    if start == end {
        return Err(cursor.error(Kind::Empty));
    }
    let content = &input[start..end];

    if cursor.eat('#') {
        parse_hex(&mut cursor)
    } else if content.starts_with("rgb") {
        cursor.pos += 3;
        parse_rgb_function(&mut cursor)
    } else {
        NAMES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(content))
            .map(|&(_, color)| color)
            .ok_or_else(|| cursor.error(Kind::UnknownFormat))
    }
}

/// Parses the digits after `#`.
fn parse_hex(cursor: &mut Cursor<'_>) -> Result<Rgb, ParseColorError> {
    let digits_start = cursor.pos;
    let mut digits = [0u8; 6];
    let mut count = 0;
    for (index, ch) in cursor.rest().char_indices() {
        let Some(value) = ch.to_digit(16) else {
            return Err(ParseColorError::new(
                Kind::InvalidHexDigit,
                digits_start + index,
            ));
        };
        if count < digits.len() {
            // `to_digit(16)` returns at most 15.
            digits[count] = u8::try_from(value).expect("hex digit fits in u8");
        }
        count += 1;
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
        _ => Err(ParseColorError::new(Kind::InvalidHexLength, digits_start)),
    }
}

/// Parses `(r, g, b)` after the `rgb` keyword.
fn parse_rgb_function(cursor: &mut Cursor<'_>) -> Result<Rgb, ParseColorError> {
    if !cursor.eat('(') {
        return Err(cursor.error(Kind::ExpectedOpenParen));
    }

    let mut channels = [0u8; 3];
    for (index, channel) in channels.iter_mut().enumerate() {
        cursor.skip_spaces();
        *channel = parse_channel(cursor)?;
        cursor.skip_spaces();
        let (separator, kind) = if index < 2 {
            (',', Kind::ExpectedComma)
        } else {
            (')', Kind::ExpectedCloseParen)
        };
        if !cursor.eat(separator) {
            return Err(cursor.error(kind));
        }
    }

    cursor.skip_spaces();
    if !cursor.rest().is_empty() {
        return Err(cursor.error(Kind::TrailingCharacters));
    }
    let [r, g, b] = channels;
    Ok(Rgb { r, g, b })
}

/// Parses one decimal channel value from 0 to 255.
fn parse_channel(cursor: &mut Cursor<'_>) -> Result<u8, ParseColorError> {
    let number_start = cursor.pos;
    let rest = cursor.rest();
    let len = rest.bytes().take_while(u8::is_ascii_digit).count();
    if len == 0 {
        return Err(cursor.error(Kind::ExpectedNumber));
    }
    // Only ASCII digits remain, so parsing fails only on overflow.
    let value = rest[..len]
        .parse::<u8>()
        .map_err(|_| ParseColorError::new(Kind::OutOfRange, number_start))?;
    cursor.pos += len;
    Ok(value)
}

/// A position within the trimmed part of the input, `input[..end]`.
struct Cursor<'a> {
    input: &'a str,
    pos: usize,
    end: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.input[self.pos..self.end]
    }

    fn eat(&mut self, expected: char) -> bool {
        let found = self.rest().starts_with(expected);
        if found {
            self.pos += expected.len_utf8();
        }
        found
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.pos += rest.len() - rest.trim_start_matches(' ').len();
    }

    fn error(&self, kind: Kind) -> ParseColorError {
        ParseColorError::new(kind, self.pos)
    }
}
