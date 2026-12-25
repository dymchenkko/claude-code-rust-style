//! Integration tests for `parse_color`.

use colorparse::{ParseColorError, ParseColorErrorKind as Kind, Rgb, parse_color};

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[track_caller]
fn ok(text: &str, expected: Rgb) {
    assert_eq!(parse_color(text), Ok(expected), "input: {text:?}");
}

#[track_caller]
fn err(text: &str, kind: Kind, offset: usize) {
    let error = parse_color(text).expect_err(text);
    assert_eq!(
        (error.kind(), error.offset()),
        (kind, offset),
        "input: {text:?}"
    );
    assert!(text.is_char_boundary(error.offset()));
}

#[test]
fn short_hex() {
    ok("#f80", rgb(255, 136, 0));
    ok("#000", rgb(0, 0, 0));
    ok("#FfF", rgb(255, 255, 255));
    ok("#123", rgb(0x11, 0x22, 0x33));
}

#[test]
fn long_hex() {
    ok("#ff8800", rgb(255, 136, 0));
    ok("#FF8800", rgb(255, 136, 0));
    ok("#0a0B0c", rgb(10, 11, 12));
}

#[test]
fn rgb_function() {
    ok("rgb(255, 136, 0)", rgb(255, 136, 0));
    ok("rgb(255,136,0)", rgb(255, 136, 0));
    ok("rgb(  1 ,  2 ,  3  )", rgb(1, 2, 3));
    ok("rgb(0,0,0)", rgb(0, 0, 0));
    ok("rgb(007, 0255, 10)", rgb(7, 255, 10));
}

#[test]
fn names() {
    ok("black", rgb(0, 0, 0));
    ok("white", rgb(255, 255, 255));
    ok("red", rgb(255, 0, 0));
    ok("green", rgb(0, 128, 0));
    ok("blue", rgb(0, 0, 255));
    ok("BLUE", rgb(0, 0, 255));
    ok("GreEn", rgb(0, 128, 0));
}

#[test]
fn surrounding_spaces_are_ignored() {
    ok("  #f80  ", rgb(255, 136, 0));
    ok(" rgb(1, 2, 3) ", rgb(1, 2, 3));
    ok("   red", rgb(255, 0, 0));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
    let error = "#f8".parse::<Rgb>().unwrap_err();
    assert_eq!(error.kind(), Kind::InvalidHexLength);
}

#[test]
fn accepts_owned_strings() {
    assert_eq!(parse_color(String::from("red")), Ok(rgb(255, 0, 0)));
}

#[test]
fn empty() {
    err("", Kind::Empty, 0);
    err("   ", Kind::Empty, 3);
}

#[test]
fn unknown_format() {
    err("purple", Kind::UnknownFormat, 0);
    err("  ff8800", Kind::UnknownFormat, 2);
    err("re d", Kind::UnknownFormat, 0);
    err("\tred", Kind::UnknownFormat, 0);
}

#[test]
fn bad_hex_length() {
    err("#", Kind::InvalidHexLength, 1);
    err("#ff", Kind::InvalidHexLength, 1);
    err("#ff88", Kind::InvalidHexLength, 1);
    err("  #ff8800a", Kind::InvalidHexLength, 3);
    err("#ff88000000000", Kind::InvalidHexLength, 1);
}

#[test]
fn bad_hex_digit() {
    err("#ffg", Kind::InvalidHexDigit, 3);
    err("#ff 800", Kind::InvalidHexDigit, 3);
    err("#ffé800", Kind::InvalidHexDigit, 3);
    err("##f80", Kind::InvalidHexDigit, 1);
}

#[test]
fn bad_rgb_syntax() {
    err("rgb", Kind::ExpectedOpenParen, 3);
    err("rgb 1, 2, 3)", Kind::ExpectedOpenParen, 3);
    err("rgb (1, 2, 3)", Kind::ExpectedOpenParen, 3);
    err("RGB(1, 2, 3)", Kind::UnknownFormat, 0);
    err("rgb(1, 2, 3", Kind::ExpectedCloseParen, 11);
    err("rgb(1, 2, 3  ", Kind::ExpectedCloseParen, 11);
    err("rgb(1, 2, 3, 4)", Kind::ExpectedCloseParen, 11);
    err("rgb(1, 2)", Kind::ExpectedComma, 8);
    err("rgb(1 2 3)", Kind::ExpectedComma, 6);
    err("rgb(1, , 3)", Kind::ExpectedNumber, 7);
    err("rgb()", Kind::ExpectedNumber, 4);
    err("rgb(-1, 2, 3)", Kind::ExpectedNumber, 4);
    err("rgb(+1, 2, 3)", Kind::ExpectedNumber, 4);
    err("rgb(1.5, 2, 3)", Kind::ExpectedComma, 5);
    err("rgb(1, 2, 3) x", Kind::TrailingCharacters, 13);
    err("rgb(1, 2, 3))", Kind::TrailingCharacters, 12);
}

#[test]
fn out_of_range() {
    err("rgb(256, 0, 0)", Kind::OutOfRange, 4);
    err("rgb(0, 0,  300)", Kind::OutOfRange, 11);
    err("rgb(0, 99999999999999999999999, 0)", Kind::OutOfRange, 7);
}

#[test]
fn error_display() {
    let error = parse_color("rgb(0, 300, 0)").unwrap_err();
    assert_eq!(
        error.to_string(),
        "invalid color at byte 7: channel value is greater than 255"
    );
}

#[test]
fn error_is_std_error_and_thread_safe() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseColorError>();
}
