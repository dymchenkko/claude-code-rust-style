//! Tests for the public `parse_color` API.

use colorparse::{ParseColorError, ParseColorErrorKind as Kind, Rgb, parse_color};

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[track_caller]
fn ok(input: &str, expected: Rgb) {
    assert_eq!(parse_color(input), Ok(expected), "input: {input:?}");
}

#[track_caller]
fn fails(input: &str, kind: Kind, offset: usize) {
    let err = parse_color(input).expect_err(input);
    assert_eq!(
        (err.kind(), err.offset()),
        (kind, offset),
        "input: {input:?}"
    );
    assert!(input.is_char_boundary(err.offset()));
}

#[test]
fn short_hex_doubles_digits() {
    ok("#f80", rgb(255, 136, 0));
    ok("#000", rgb(0, 0, 0));
    ok("#AbC", rgb(0xaa, 0xbb, 0xcc));
}

#[test]
fn long_hex() {
    ok("#ff8800", rgb(255, 136, 0));
    ok("#FF8800", rgb(255, 136, 0));
    ok("#0a1B2c", rgb(0x0a, 0x1b, 0x2c));
}

#[test]
fn rgb_function() {
    ok("rgb(255, 136, 0)", rgb(255, 136, 0));
    ok("rgb(0,0,0)", rgb(0, 0, 0));
    ok("rgb(  1 ,2 ,  3  )", rgb(1, 2, 3));
    ok("RGB(1,2,3)", rgb(1, 2, 3));
    ok("rgb(\t1,\t2,\t3\t)", rgb(1, 2, 3));
    ok("rgb(007, 0255, 0)", rgb(7, 255, 0));
}

#[test]
fn names() {
    ok("black", rgb(0, 0, 0));
    ok("white", rgb(255, 255, 255));
    ok("red", rgb(255, 0, 0));
    ok("green", rgb(0, 128, 0));
    ok("blue", rgb(0, 0, 255));
    ok("BLUE", rgb(0, 0, 255));
    ok("GrEeN", rgb(0, 128, 0));
}

#[test]
fn surrounding_whitespace_is_ignored() {
    ok("  #f80  ", rgb(255, 136, 0));
    ok("\t red \n", rgb(255, 0, 0));
    ok(" rgb(1, 2, 3) ", rgb(1, 2, 3));
}

#[test]
fn from_str_matches_parse_color() {
    assert_eq!("#f80".parse::<Rgb>(), Ok(rgb(255, 136, 0)));
    assert_eq!("bad".parse::<Rgb>(), parse_color("bad"));
}

#[test]
fn empty_input() {
    fails("", Kind::Empty, 0);
    fails("   ", Kind::Empty, 3);
}

#[test]
fn unknown_format() {
    fails("purple", Kind::UnknownFormat, 0);
    fails("  redd", Kind::UnknownFormat, 2);
    fails("123", Kind::UnknownFormat, 0);
    fails("ff8800", Kind::UnknownFormat, 0);
    fails("é", Kind::UnknownFormat, 0);
}

#[test]
fn hex_errors() {
    fails("#", Kind::InvalidHexLength, 0);
    fails("#ff", Kind::InvalidHexLength, 0);
    fails("#ff88", Kind::InvalidHexLength, 0);
    fails("#ff8800a", Kind::InvalidHexLength, 0);
    fails("  #12345", Kind::InvalidHexLength, 2);
    fails("#ff8g00", Kind::InvalidHexDigit, 4);
    fails("#ff 880", Kind::InvalidHexDigit, 3);
    fails("#f8é", Kind::InvalidHexDigit, 3);
}

#[test]
fn rgb_value_out_of_range() {
    fails("rgb(256, 0, 0)", Kind::NumberOutOfRange, 4);
    fails("rgb(0, 0, 1000)", Kind::NumberOutOfRange, 10);
    fails(
        "rgb(0, 99999999999999999999999, 0)",
        Kind::NumberOutOfRange,
        7,
    );
}

#[test]
fn rgb_missing_parentheses() {
    fails("rgb", Kind::MissingOpenParen, 3);
    fails("rgb 1, 2, 3)", Kind::MissingOpenParen, 3);
    fails("rgb (1, 2, 3)", Kind::MissingOpenParen, 3);
    fails("rgb(1, 2, 3", Kind::MissingCloseParen, 11);
    fails("rgb(1, 2, 3 ", Kind::MissingCloseParen, 11);
    fails("rgb(1, 2, 3]", Kind::MissingCloseParen, 11);
}

#[test]
fn rgb_wrong_number_of_values() {
    fails("rgb(1, 2)", Kind::ExpectedComma, 8);
    fails("rgb(1, 2, 3, 4)", Kind::MissingCloseParen, 11);
    fails("rgb()", Kind::ExpectedNumber, 4);
    fails("rgb(1, , 3)", Kind::ExpectedNumber, 7);
    fails("rgb(1 2 3)", Kind::ExpectedComma, 6);
}

#[test]
fn rgb_rejects_non_integers() {
    fails("rgb(-1, 0, 0)", Kind::ExpectedNumber, 4);
    fails("rgb(+1, 0, 0)", Kind::ExpectedNumber, 4);
    fails("rgb(1.5, 0, 0)", Kind::ExpectedComma, 5);
}

#[test]
fn trailing_input() {
    fails("red!", Kind::TrailingInput, 3);
    fails("red blue", Kind::TrailingInput, 4);
    fails("rgb(1, 2, 3)x", Kind::TrailingInput, 12);
    fails("rgb(1, 2, 3) )", Kind::TrailingInput, 13);
}

#[test]
fn error_display_mentions_kind_and_offset() {
    let err = parse_color("rgb(1, 2, 300)").unwrap_err();
    assert_eq!(
        err.to_string(),
        "number must be between 0 and 255 at byte offset 10"
    );
}

#[test]
fn error_is_thread_safe_std_error() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseColorError>();
}
