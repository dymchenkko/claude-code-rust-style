//! Integration tests for `parse_color`.

use colorparse::{ErrorKind, ParseError, Rgb, parse_color};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// Asserts that `text` fails with `kind` at byte `offset`.
#[track_caller]
fn assert_err(text: &str, kind: ErrorKind, offset: usize) {
    let err = parse_color(text).expect_err(text);
    assert_eq!((err.kind(), err.offset()), (kind, offset), "input {text:?}");
}

#[test]
fn short_hex_doubles_each_digit() {
    assert_eq!(parse_color("#f80").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#000").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("#1a9").unwrap(), rgb(0x11, 0xaa, 0x99));
}

#[test]
fn short_and_long_hex_agree() {
    for (short, long) in [
        ("#f80", "#ff8800"),
        ("#abc", "#aabbcc"),
        ("#fff", "#ffffff"),
    ] {
        assert_eq!(parse_color(short).unwrap(), parse_color(long).unwrap());
    }
}

#[test]
fn long_hex() {
    assert_eq!(parse_color("#ff8800").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#012345").unwrap(), rgb(0x01, 0x23, 0x45));
}

#[test]
fn hex_is_case_insensitive() {
    assert_eq!(parse_color("#FF8800").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("#aBcDeF").unwrap(), rgb(0xab, 0xcd, 0xef));
}

#[test]
fn rgb_function() {
    assert_eq!(parse_color("rgb(255, 136, 0)").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color("rgb(0,0,0)").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("rgb(  1 ,2 ,  3  )").unwrap(), rgb(1, 2, 3));
    assert_eq!(parse_color("RGB(10, 20, 30)").unwrap(), rgb(10, 20, 30));
    assert_eq!(parse_color("rgb(007, 0255, 0)").unwrap(), rgb(7, 255, 0));
}

#[test]
fn names() {
    assert_eq!(parse_color("black").unwrap(), rgb(0, 0, 0));
    assert_eq!(parse_color("white").unwrap(), rgb(255, 255, 255));
    assert_eq!(parse_color("red").unwrap(), rgb(255, 0, 0));
    assert_eq!(parse_color("green").unwrap(), rgb(0, 128, 0));
    assert_eq!(parse_color("blue").unwrap(), rgb(0, 0, 255));
    assert_eq!(parse_color("BLUE").unwrap(), rgb(0, 0, 255));
    assert_eq!(parse_color("GrEeN").unwrap(), rgb(0, 128, 0));
}

#[test]
fn surrounding_spaces_are_ignored() {
    assert_eq!(parse_color("  #f80  ").unwrap(), rgb(255, 136, 0));
    assert_eq!(parse_color(" rgb(1, 2, 3) ").unwrap(), rgb(1, 2, 3));
    assert_eq!(parse_color("   red").unwrap(), rgb(255, 0, 0));
}

#[test]
fn accepts_owned_strings_and_from_str() {
    assert_eq!(parse_color(String::from("#f80")).unwrap(), rgb(255, 136, 0));
    assert_eq!("rgb(255,136,0)".parse::<Rgb>().unwrap(), rgb(255, 136, 0));
    assert_eq!(
        "bogus".parse::<Rgb>().unwrap_err().kind(),
        ErrorKind::UnknownFormat
    );
}

#[test]
fn empty_input() {
    assert_err("", ErrorKind::Empty, 0);
    assert_err("   ", ErrorKind::Empty, 3);
}

#[test]
fn unknown_format_points_at_first_non_space() {
    assert_err("purple", ErrorKind::UnknownFormat, 0);
    assert_err("  ff8800", ErrorKind::UnknownFormat, 2);
    assert_err("re d", ErrorKind::UnknownFormat, 0);
    assert_err("é", ErrorKind::UnknownFormat, 0);
}

#[test]
fn hex_errors() {
    assert_err("#ff88", ErrorKind::HexLength, 1);
    assert_err("#ff88000", ErrorKind::HexLength, 1);
    assert_err("  #", ErrorKind::HexLength, 3);
    assert_err("#ff88zz", ErrorKind::InvalidHexDigit, 5);
    assert_err("#f 80", ErrorKind::InvalidHexDigit, 2);
    assert_err("#ffé", ErrorKind::InvalidHexDigit, 3);
    assert_err("##fff", ErrorKind::InvalidHexDigit, 1);
}

#[test]
fn rgb_out_of_range_points_at_number() {
    assert_err("rgb(256, 0, 0)", ErrorKind::OutOfRange, 4);
    assert_err("rgb(0, 0,  1000)", ErrorKind::OutOfRange, 11);
    assert_err("rgb(0, 99999999999999999999, 0)", ErrorKind::OutOfRange, 7);
}

#[test]
fn rgb_structure_errors() {
    assert_err("rgb", ErrorKind::ExpectedOpenParen, 3);
    assert_err("rgb (1, 2, 3)", ErrorKind::ExpectedOpenParen, 3);
    assert_err("rgb(1, 2, 3", ErrorKind::ExpectedCloseParen, 11);
    assert_err("rgb(1, 2, 3   ", ErrorKind::ExpectedCloseParen, 11); // trailing spaces are trimmed first
    assert_err("rgb(1, 2, 3, 4)", ErrorKind::ExpectedCloseParen, 11);
    assert_err("rgb(1, 2)", ErrorKind::ExpectedComma, 8);
    assert_err("rgb(1 2, 3)", ErrorKind::ExpectedComma, 6);
    assert_err("rgb(1, , 3)", ErrorKind::ExpectedNumber, 7);
    assert_err("rgb(-1, 2, 3)", ErrorKind::ExpectedNumber, 4);
    assert_err("rgb(1.5, 2, 3)", ErrorKind::ExpectedComma, 5);
    assert_err("rgb()", ErrorKind::ExpectedNumber, 4);
    assert_err("rgb(1, 2, 3) x", ErrorKind::TrailingInput, 13);
    assert_err("rgb(1, 2, 3))", ErrorKind::TrailingInput, 12);
}

#[test]
fn offsets_are_relative_to_original_input() {
    let text = "   rgb(1, 2, 300)";
    let err = parse_color(text).unwrap_err();
    assert_eq!(&text[err.offset()..err.offset() + 3], "300");
}

#[test]
fn error_display_mentions_kind_and_offset() {
    let err: ParseError = parse_color("#ff88").unwrap_err();
    let text = err.to_string();
    assert!(text.contains("3 or 6"), "{text}");
    assert!(text.contains('1'), "{text}");
}

#[test]
fn error_is_std_error_send_sync() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();
}
