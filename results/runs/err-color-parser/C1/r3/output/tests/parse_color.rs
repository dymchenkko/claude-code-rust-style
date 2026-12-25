//! Tests for the public `colorparse` API.

use colorparse::{ErrorKind, ParseColorError, Rgb, parse_color};

const ORANGE: Rgb = Rgb {
    r: 255,
    g: 136,
    b: 0,
};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// Asserts that `input` fails with `kind` at byte `offset`.
#[track_caller]
fn assert_error(input: &str, kind: ErrorKind, offset: usize) {
    let err = parse_color(input).expect_err(input);
    assert_eq!(
        (err.kind(), err.offset()),
        (kind, offset),
        "input: {input:?}"
    );
}

#[test]
fn parses_short_hex() {
    assert_eq!(parse_color("#f80"), Ok(ORANGE));
    assert_eq!(parse_color("#F80"), Ok(ORANGE));
    assert_eq!(parse_color("#000"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("#abc"), Ok(rgb(0xaa, 0xbb, 0xcc)));
}

#[test]
fn parses_long_hex() {
    assert_eq!(parse_color("#ff8800"), Ok(ORANGE));
    assert_eq!(parse_color("#FF8800"), Ok(ORANGE));
    assert_eq!(parse_color("#12aB9f"), Ok(rgb(0x12, 0xab, 0x9f)));
}

#[test]
fn parses_rgb_function() {
    assert_eq!(parse_color("rgb(255, 136, 0)"), Ok(ORANGE));
    assert_eq!(parse_color("rgb(255,136,0)"), Ok(ORANGE));
    assert_eq!(parse_color("rgb(  255 ,136  ,  0  )"), Ok(ORANGE));
    assert_eq!(parse_color("RGB(255, 136, 0)"), Ok(ORANGE));
    assert_eq!(parse_color("rgb(0, 0, 0)"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("rgb(007, 0255, 1)"), Ok(rgb(7, 255, 1)));
}

#[test]
fn parses_names() {
    assert_eq!(parse_color("black"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("white"), Ok(rgb(255, 255, 255)));
    assert_eq!(parse_color("red"), Ok(rgb(255, 0, 0)));
    assert_eq!(parse_color("green"), Ok(rgb(0, 128, 0)));
    assert_eq!(parse_color("blue"), Ok(rgb(0, 0, 255)));
    assert_eq!(parse_color("GrEeN"), Ok(rgb(0, 128, 0)));
}

#[test]
fn ignores_surrounding_spaces() {
    assert_eq!(parse_color("  #f80  "), Ok(ORANGE));
    assert_eq!(parse_color(" rgb(255, 136, 0) "), Ok(ORANGE));
    assert_eq!(parse_color("   red"), Ok(rgb(255, 0, 0)));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(ORANGE));
    assert_eq!("nope".parse::<Rgb>(), parse_color("nope"));
}

#[test]
fn rejects_empty_input() {
    assert_error("", ErrorKind::Empty, 0);
    assert_error("   ", ErrorKind::Empty, 3);
}

#[test]
fn rejects_wrong_hex_length() {
    assert_error("#", ErrorKind::InvalidHexLength, 0);
    assert_error("#ff", ErrorKind::InvalidHexLength, 0);
    assert_error("#ff88", ErrorKind::InvalidHexLength, 0);
    assert_error("#ff880", ErrorKind::InvalidHexLength, 0);
    assert_error("  #ff88000", ErrorKind::InvalidHexLength, 2);
}

#[test]
fn rejects_invalid_hex_digit() {
    assert_error("#ff880g", ErrorKind::InvalidHexDigit, 6);
    assert_error("#xyz", ErrorKind::InvalidHexDigit, 1);
    assert_error(" #f8z", ErrorKind::InvalidHexDigit, 4);
}

#[test]
fn rejects_out_of_range_values() {
    assert_error("rgb(256, 0, 0)", ErrorKind::ValueOutOfRange, 4);
    assert_error("rgb(0, 1000, 0)", ErrorKind::ValueOutOfRange, 7);
    assert_error(
        "rgb(0, 0,  99999999999999999999)",
        ErrorKind::ValueOutOfRange,
        11,
    );
}

#[test]
fn rejects_missing_parentheses() {
    assert_error("rgb", ErrorKind::ExpectedOpenParen, 3);
    assert_error("rgb 255, 136, 0)", ErrorKind::ExpectedOpenParen, 3);
    assert_error("rgb (255, 136, 0)", ErrorKind::ExpectedOpenParen, 3);
    assert_error("rgb(255, 136, 0", ErrorKind::ExpectedCloseParen, 15);
    assert_error("rgb(255, 136, 0 ", ErrorKind::ExpectedCloseParen, 16);
}

#[test]
fn rejects_malformed_components() {
    assert_error("rgb()", ErrorKind::ExpectedNumber, 4);
    assert_error("rgb(255, , 0)", ErrorKind::ExpectedNumber, 9);
    assert_error("rgb(-1, 0, 0)", ErrorKind::ExpectedNumber, 4);
    assert_error("rgb(1.5, 0, 0)", ErrorKind::ExpectedComma, 5);
    assert_error("rgb(255 136, 0)", ErrorKind::ExpectedComma, 8);
    assert_error("rgb(1, 2)", ErrorKind::ExpectedComma, 8);
    assert_error("rgb(1, 2, 3, 4)", ErrorKind::ExpectedCloseParen, 11);
}

#[test]
fn rejects_unknown_names() {
    assert_error("orange", ErrorKind::UnknownName, 0);
    assert_error(" redd", ErrorKind::UnknownName, 1);
    assert_error("rgba(1, 2, 3, 4)", ErrorKind::UnknownName, 0);
}

#[test]
fn rejects_unrecognized_format() {
    assert_error("123", ErrorKind::UnrecognizedFormat, 0);
    assert_error("(1, 2, 3)", ErrorKind::UnrecognizedFormat, 0);
    assert_error("é", ErrorKind::UnrecognizedFormat, 0);
}

#[test]
fn rejects_trailing_characters() {
    assert_error("#f80 x", ErrorKind::TrailingCharacters, 5);
    assert_error("red;", ErrorKind::TrailingCharacters, 3);
    assert_error("rgb(1, 2, 3))", ErrorKind::TrailingCharacters, 12);
    assert_error("#f80é", ErrorKind::TrailingCharacters, 4);
}

#[test]
fn offsets_are_char_boundaries() {
    for input in ["é", "#f80é", "rgb(é", "rgb(1é", "  ééé"] {
        let err = parse_color(input).expect_err(input);
        assert!(input.is_char_boundary(err.offset()), "input: {input:?}");
    }
}

#[test]
fn error_displays_kind_and_offset() {
    let err = parse_color("rgb(1, 2, 300)").unwrap_err();
    assert_eq!(
        err.to_string(),
        "value is greater than 255 at byte offset 10"
    );
    let _: &dyn std::error::Error = &err;
}

#[test]
fn error_type_is_send_sync_and_static() {
    fn assert_traits<T: Send + Sync + 'static>() {}
    assert_traits::<ParseColorError>();
}
