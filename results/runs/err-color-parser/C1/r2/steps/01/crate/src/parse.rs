//! The color string parser.

use std::str::FromStr;

use crate::error::{ParseColorError, ParseColorErrorKind as Kind};
use crate::rgb::Rgb;

/// Named colors, with lowercase names.
const NAMED_COLORS: &[(&str, Rgb)] = &[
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
/// Returns a [`ParseColorError`] when `text` is not a valid color. Its
/// [`offset`](ParseColorError::offset) is the byte offset in `text` where the problem starts:
///
/// - [`InvalidHexLength`](Kind::InvalidHexLength) points at the `#`.
/// - [`UnknownFormat`](Kind::UnknownFormat) points at the first non-space character.
/// - [`Empty`](Kind::Empty) points at the end of `text`.
/// - Every other kind points at the offending character, or at the end of the text after
///   trailing spaces are removed if the text ends too early.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ParseColorErrorKind, Rgb};
///
/// assert_eq!(parse_color(" #F80 "), Ok(Rgb { r: 255, g: 136, b: 0 }));
/// assert_eq!(parse_color("rgb(255,136,0)"), Ok(Rgb { r: 255, g: 136, b: 0 }));
/// assert_eq!(parse_color("Green"), Ok(Rgb { r: 0, g: 128, b: 0 }));
///
/// let err = parse_color("#ff88zz").unwrap_err();
/// assert_eq!(err.offset(), 5);
/// assert_eq!(err.kind(), ParseColorErrorKind::InvalidHexDigit);
/// ```
pub fn parse_color(text: &str) -> Result<Rgb, ParseColorError> {
    let start = text.len() - text.trim_start_matches(' ').len();
    let body = text.trim_matches(' ');
    if body.is_empty() {
        return Err(ParseColorError::new(text.len(), Kind::Empty));
    }
    if let Some(digits) = body.strip_prefix('#') {
        parse_hex(digits, start)
    } else if let Some(rest) = body.strip_prefix("rgb") {
        Parser {
            text: rest,
            base: start + "rgb".len(),
            pos: 0,
        }
        .parse_rgb_args()
    } else {
        NAMED_COLORS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(body))
            .map(|&(_, color)| color)
            .ok_or(ParseColorError::new(start, Kind::UnknownFormat))
    }
}

impl FromStr for Rgb {
    type Err = ParseColorError;

    /// Parses a color string; equivalent to [`parse_color`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_color(s)
    }
}

/// Parses the hex digits following a `#` located at byte `hash_offset`.
fn parse_hex(digits: &str, hash_offset: usize) -> Result<Rgb, ParseColorError> {
    let digits_offset = hash_offset + 1;
    let mut values = Vec::with_capacity(6);
    for (i, c) in digits.char_indices() {
        let value = c.to_digit(16).ok_or(ParseColorError::new(
            digits_offset + i,
            Kind::InvalidHexDigit,
        ))?;
        // `to_digit(16)` returns at most 15, so the cast is lossless.
        values.push(value as u8);
    }
    match values[..] {
        [r, g, b] => Ok(Rgb {
            r: r * 17,
            g: g * 17,
            b: b * 17,
        }),
        [r1, r2, g1, g2, b1, b2] => Ok(Rgb {
            r: r1 * 16 + r2,
            g: g1 * 16 + g2,
            b: b1 * 16 + b2,
        }),
        _ => Err(ParseColorError::new(hash_offset, Kind::InvalidHexLength)),
    }
}

/// A cursor over the text following `rgb`.
struct Parser<'a> {
    /// The text after `rgb`, with trailing spaces removed.
    text: &'a str,
    /// The byte offset of `text` within the original input.
    base: usize,
    /// The current byte offset within `text`.
    pos: usize,
}

impl Parser<'_> {
    /// Parses `(r, g, b)` and requires it to span the rest of the text.
    fn parse_rgb_args(mut self) -> Result<Rgb, ParseColorError> {
        self.expect(b'(', Kind::ExpectedOpenParen)?;
        let r = self.parse_component()?;
        self.expect(b',', Kind::ExpectedComma)?;
        let g = self.parse_component()?;
        self.expect(b',', Kind::ExpectedComma)?;
        let b = self.parse_component()?;
        self.expect(b')', Kind::ExpectedCloseParen)?;
        self.skip_spaces();
        if self.pos < self.text.len() {
            return Err(self.error(Kind::TrailingCharacters));
        }
        Ok(Rgb { r, g, b })
    }

    /// Parses a decimal number from 0 to 255, surrounded by optional spaces.
    fn parse_component(&mut self) -> Result<u8, ParseColorError> {
        self.skip_spaces();
        let number_start = self.pos;
        let digits = self.text.as_bytes()[self.pos..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            return Err(self.error(Kind::ExpectedNumber));
        }
        self.pos += digits;
        // Parsing fails only on overflow, since the slice holds at least one ASCII digit.
        let value = self.text[number_start..self.pos]
            .parse::<u8>()
            .map_err(|_| ParseColorError::new(self.base + number_start, Kind::ValueOutOfRange))?;
        self.skip_spaces();
        Ok(value)
    }

    /// Consumes `expected` at the current position, or fails with `kind`.
    fn expect(&mut self, expected: u8, kind: Kind) -> Result<(), ParseColorError> {
        if self.text.as_bytes().get(self.pos) == Some(&expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(kind))
        }
    }

    fn skip_spaces(&mut self) {
        while self.text.as_bytes().get(self.pos) == Some(&b' ') {
            self.pos += 1;
        }
    }

    /// Returns an error of `kind` at the current position.
    fn error(&self, kind: Kind) -> ParseColorError {
        ParseColorError::new(self.base + self.pos, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// Asserts that parsing `text` fails at `offset` with `kind`.
    #[track_caller]
    fn assert_error(text: &str, offset: usize, kind: Kind) {
        assert_eq!(
            parse_color(text),
            Err(ParseColorError::new(offset, kind)),
            "input: {text:?}"
        );
    }

    #[test]
    fn parses_short_hex() {
        assert_eq!(parse_color("#f80"), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color("#000"), Ok(rgb(0, 0, 0)));
        assert_eq!(parse_color("#FfF"), Ok(rgb(255, 255, 255)));
    }

    #[test]
    fn parses_long_hex() {
        assert_eq!(parse_color("#ff8800"), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color("#FF8800"), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color("#0a1B2c"), Ok(rgb(10, 27, 44)));
    }

    #[test]
    fn parses_rgb_function() {
        assert_eq!(parse_color("rgb(255, 136, 0)"), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color("rgb(255,136,0)"), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color("rgb(  1 ,2  ,  3  )"), Ok(rgb(1, 2, 3)));
        assert_eq!(parse_color("rgb(0, 0, 0)"), Ok(rgb(0, 0, 0)));
        assert_eq!(parse_color("rgb(007, 0255, 10)"), Ok(rgb(7, 255, 10)));
    }

    #[test]
    fn parses_names_case_insensitively() {
        assert_eq!(parse_color("black"), Ok(rgb(0, 0, 0)));
        assert_eq!(parse_color("white"), Ok(rgb(255, 255, 255)));
        assert_eq!(parse_color("red"), Ok(rgb(255, 0, 0)));
        assert_eq!(parse_color("green"), Ok(rgb(0, 128, 0)));
        assert_eq!(parse_color("blue"), Ok(rgb(0, 0, 255)));
        assert_eq!(parse_color("BLUE"), Ok(rgb(0, 0, 255)));
        assert_eq!(parse_color("GrEeN"), Ok(rgb(0, 128, 0)));
    }

    #[test]
    fn ignores_surrounding_spaces() {
        assert_eq!(parse_color("  #f80  "), Ok(rgb(255, 136, 0)));
        assert_eq!(parse_color(" rgb(1, 2, 3) "), Ok(rgb(1, 2, 3)));
        assert_eq!(parse_color("   red"), Ok(rgb(255, 0, 0)));
    }

    #[test]
    fn from_str_matches_parse_color() {
        assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
        assert_eq!("nope".parse::<Rgb>(), parse_color("nope"));
    }

    #[test]
    fn rejects_empty_input() {
        assert_error("", 0, Kind::Empty);
        assert_error("   ", 3, Kind::Empty);
    }

    #[test]
    fn rejects_unknown_format() {
        assert_error("purple", 0, Kind::UnknownFormat);
        assert_error("  ff8800", 2, Kind::UnknownFormat);
        assert_error("re d", 0, Kind::UnknownFormat);
        assert_error("RGB(1, 2, 3)", 0, Kind::UnknownFormat);
        assert_error("\tred", 0, Kind::UnknownFormat);
    }

    #[test]
    fn rejects_wrong_hex_length() {
        assert_error("#", 0, Kind::InvalidHexLength);
        assert_error("#ff", 0, Kind::InvalidHexLength);
        assert_error("#ff88", 0, Kind::InvalidHexLength);
        assert_error("  #ff88001", 2, Kind::InvalidHexLength);
    }

    #[test]
    fn rejects_invalid_hex_digit() {
        assert_error("#ff88zz", 5, Kind::InvalidHexDigit);
        assert_error(" #g00", 2, Kind::InvalidHexDigit);
        assert_error("#f8 0", 3, Kind::InvalidHexDigit);
        assert_error("#ffé", 3, Kind::InvalidHexDigit);
    }

    #[test]
    fn rejects_missing_open_paren() {
        assert_error("rgb", 3, Kind::ExpectedOpenParen);
        assert_error("rgb 1, 2, 3)", 3, Kind::ExpectedOpenParen);
        assert_error("rgba(1, 2, 3, 4)", 3, Kind::ExpectedOpenParen);
    }

    #[test]
    fn rejects_missing_close_paren() {
        assert_error("rgb(1, 2, 3", 11, Kind::ExpectedCloseParen);
        assert_error("rgb(1, 2, 3   ", 11, Kind::ExpectedCloseParen);
        assert_error("rgb(1, 2, 3, 4)", 11, Kind::ExpectedCloseParen);
        assert_error("rgb(1, 2, 3 x)", 12, Kind::ExpectedCloseParen);
    }

    #[test]
    fn rejects_out_of_range_value() {
        assert_error("rgb(256, 0, 0)", 4, Kind::ValueOutOfRange);
        assert_error("rgb(255, 300, 0)", 9, Kind::ValueOutOfRange);
        assert_error("rgb(0, 0, 99999999999999999999)", 10, Kind::ValueOutOfRange);
    }

    #[test]
    fn rejects_missing_number() {
        assert_error("rgb()", 4, Kind::ExpectedNumber);
        assert_error("rgb(1, , 3)", 7, Kind::ExpectedNumber);
        assert_error("rgb(-1, 2, 3)", 4, Kind::ExpectedNumber);
        assert_error("rgb(+1, 2, 3)", 4, Kind::ExpectedNumber);
        assert_error("rgb(1, 2,", 9, Kind::ExpectedNumber);
    }

    #[test]
    fn rejects_missing_comma() {
        assert_error("rgb(1 2, 3)", 6, Kind::ExpectedComma);
        assert_error("rgb(1, 2)", 8, Kind::ExpectedComma);
        assert_error("rgb(1.5, 2, 3)", 5, Kind::ExpectedComma);
    }

    #[test]
    fn rejects_trailing_characters() {
        assert_error("rgb(1, 2, 3)x", 12, Kind::TrailingCharacters);
        assert_error(" rgb(1, 2, 3) )  ", 14, Kind::TrailingCharacters);
    }

    #[test]
    fn error_offsets_are_char_boundaries() {
        for text in ["#ffé", "rgb(é)", "  é", "rgb(1, 2, 3)é"] {
            let err = parse_color(text).unwrap_err();
            assert!(text.is_char_boundary(err.offset()), "input: {text:?}");
        }
    }

    #[test]
    fn error_displays_kind_and_offset() {
        let err = parse_color("rgb(1, 2, 300)").unwrap_err();
        assert_eq!(
            err.to_string(),
            "value must be between 0 and 255 at byte 10"
        );
    }
}
