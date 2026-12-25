//! Tests for the public `colorparse` API.

use colorparse::{ParseColorError, ParseColorErrorKind as Kind, Rgb, parse_color};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// Asserts that parsing `text` fails at `offset` with `kind`.
#[track_caller]
fn assert_error(text: &str, offset: usize, kind: Kind) {
    let err = parse_color(text).expect_err(text);
    assert_eq!(
        (err.offset(), err.kind()),
        (offset, kind),
        "input: {text:?}"
    );
}

#[test]
fn short_hex_doubles_each_digit() {
    assert_eq!(parse_color("#f80"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#000"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("#abc"), Ok(rgb(0xaa, 0xbb, 0xcc)));
}

#[test]
fn long_hex() {
    assert_eq!(parse_color("#ff8800"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#123456"), Ok(rgb(0x12, 0x34, 0x56)));
}

#[test]
fn hex_is_case_insensitive() {
    assert_eq!(parse_color("#FF8800"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("#aBcDeF"), Ok(rgb(0xab, 0xcd, 0xef)));
    assert_eq!(parse_color("#F8a"), Ok(rgb(255, 136, 170)));
}

#[test]
fn rgb_function() {
    assert_eq!(parse_color("rgb(255, 136, 0)"), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color("rgb(0,0,0)"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("rgb(  1 ,2  ,  3  )"), Ok(rgb(1, 2, 3)));
    assert_eq!(parse_color("rgb(007, 0255, 10)"), Ok(rgb(7, 255, 10)));
}

#[test]
fn names() {
    assert_eq!(parse_color("black"), Ok(rgb(0, 0, 0)));
    assert_eq!(parse_color("white"), Ok(rgb(255, 255, 255)));
    assert_eq!(parse_color("red"), Ok(rgb(255, 0, 0)));
    assert_eq!(parse_color("green"), Ok(rgb(0, 128, 0)));
    assert_eq!(parse_color("blue"), Ok(rgb(0, 0, 255)));
}

#[test]
fn names_are_case_insensitive() {
    assert_eq!(parse_color("RED"), Ok(rgb(255, 0, 0)));
    assert_eq!(parse_color("GrEeN"), Ok(rgb(0, 128, 0)));
}

#[test]
fn surrounding_spaces_are_ignored() {
    assert_eq!(parse_color("  #f80  "), Ok(rgb(255, 136, 0)));
    assert_eq!(parse_color(" rgb(1, 2, 3) "), Ok(rgb(1, 2, 3)));
    assert_eq!(parse_color("   blue"), Ok(rgb(0, 0, 255)));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
    assert_eq!("nope".parse::<Rgb>(), parse_color("nope"));
}

#[test]
fn empty_input() {
    assert_error("", 0, Kind::Empty);
    assert_error("   ", 0, Kind::Empty);
}

#[test]
fn hex_with_wrong_digit_count() {
    assert_error("#", 1, Kind::InvalidHexLength);
    assert_error("#ff", 1, Kind::InvalidHexLength);
    assert_error("#ff88", 1, Kind::InvalidHexLength);
    assert_error("#ff88001", 1, Kind::InvalidHexLength);
    assert_error("  #ff88  ", 3, Kind::InvalidHexLength);
}

#[test]
fn hex_with_invalid_digit() {
    assert_error("#ff88zz", 5, Kind::InvalidHexDigit);
    assert_error("#g00", 1, Kind::InvalidHexDigit);
    assert_error("#f 80", 2, Kind::InvalidHexDigit);
    assert_error("##f80", 1, Kind::InvalidHexDigit);
    assert_error("#fé0", 2, Kind::InvalidHexDigit);
}

#[test]
fn rgb_component_out_of_range() {
    assert_error("rgb(256, 0, 0)", 4, Kind::ComponentOutOfRange);
    assert_error("rgb(255, 300, 0)", 9, Kind::ComponentOutOfRange);
    assert_error(
        "rgb(0, 0,  99999999999999999999)",
        11,
        Kind::ComponentOutOfRange,
    );
}

#[test]
fn rgb_missing_parentheses() {
    assert_error("rgb", 3, Kind::ExpectedOpenParen);
    assert_error("rgb 1, 2, 3)", 3, Kind::ExpectedOpenParen);
    assert_error("rgb (1, 2, 3)", 3, Kind::ExpectedOpenParen);
    assert_error("rgb(1, 2, 3", 11, Kind::ExpectedCloseParen);
    assert_error("rgb(1, 2, 3  ", 11, Kind::ExpectedCloseParen);
    assert_error("rgb(1, 2, 3 4)", 12, Kind::ExpectedCloseParen);
}

#[test]
fn rgb_wrong_number_of_components() {
    assert_error("rgb(1, 2)", 8, Kind::ExpectedComma);
    assert_error("rgb(1, 2, 3, 4)", 11, Kind::ExpectedCloseParen);
    assert_error("rgb()", 4, Kind::ExpectedNumber);
    assert_error("rgb(1, , 3)", 7, Kind::ExpectedNumber);
}

#[test]
fn rgb_non_integer_components() {
    assert_error("rgb(-1, 0, 0)", 4, Kind::ExpectedNumber);
    assert_error("rgb(+1, 0, 0)", 4, Kind::ExpectedNumber);
    assert_error("rgb(1.5, 0, 0)", 5, Kind::ExpectedComma);
    assert_error("rgb(1 2, 3)", 6, Kind::ExpectedComma);
}

#[test]
fn rgb_function_name_is_lowercase_only() {
    assert_error("RGB(1, 2, 3)", 0, Kind::UnknownName);
}

#[test]
fn unknown_names() {
    assert_error("purple", 0, Kind::UnknownName);
    assert_error("ff8800", 0, Kind::UnknownName);
    assert_error("  redd", 2, Kind::UnknownName);
    assert_error("rgba(1, 2, 3, 4)", 0, Kind::UnknownName);
}

#[test]
fn unrecognized_format() {
    assert_error("008800", 0, Kind::UnrecognizedFormat);
    assert_error(" (1, 2, 3)", 1, Kind::UnrecognizedFormat);
    assert_error("étoile", 0, Kind::UnrecognizedFormat);
}

#[test]
fn trailing_characters() {
    assert_error("red blue", 3, Kind::TrailingCharacters);
    assert_error("red!", 3, Kind::TrailingCharacters);
    assert_error("rgb(1, 2, 3))", 12, Kind::TrailingCharacters);
    assert_error("rgb(1, 2, 3) x", 12, Kind::TrailingCharacters);
}

#[test]
fn only_spaces_are_trimmed() {
    assert_error("\tred", 0, Kind::UnrecognizedFormat);
    assert_error("red\n", 3, Kind::TrailingCharacters);
}

#[test]
fn error_offset_is_char_boundary() {
    for text in ["#fé0", "redé", "rgb(1, é, 3)", "é", "#ab€"] {
        let err = parse_color(text).expect_err(text);
        assert!(text.is_char_boundary(err.offset()), "input: {text:?}");
    }
}

#[test]
fn error_display() {
    let err = parse_color("rgb(1, 2").unwrap_err();
    assert_eq!(err.to_string(), "invalid color at byte 8: expected ','");
}

#[test]
fn error_is_std_error() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseColorError>();
}
