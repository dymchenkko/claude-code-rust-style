use colorparse::{ErrorKind, ParseColorError, Rgb, parse_color};

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[track_caller]
fn ok(input: &str, expected: Rgb) {
    assert_eq!(parse_color(input), Ok(expected), "input: {input:?}");
}

#[track_caller]
fn err(input: &str, kind: ErrorKind, offset: usize) {
    let e = parse_color(input).expect_err(input);
    assert_eq!((e.kind(), e.offset()), (kind, offset), "input: {input:?}");
    assert!(input.is_char_boundary(e.offset()));
}

#[test]
fn short_hex() {
    ok("#f80", rgb(255, 136, 0));
    ok("#000", rgb(0, 0, 0));
    ok("#FfF", rgb(255, 255, 255));
    ok("#abc", rgb(0xaa, 0xbb, 0xcc));
}

#[test]
fn long_hex() {
    ok("#ff8800", rgb(255, 136, 0));
    ok("#FF8800", rgb(255, 136, 0));
    ok("#012345", rgb(0x01, 0x23, 0x45));
    ok("#aBcDeF", rgb(0xab, 0xcd, 0xef));
}

#[test]
fn rgb_function() {
    ok("rgb(255, 136, 0)", rgb(255, 136, 0));
    ok("rgb(255,136,0)", rgb(255, 136, 0));
    ok("rgb(  1 ,  2  ,3  )", rgb(1, 2, 3));
    ok("RGB(0,0,0)", rgb(0, 0, 0));
    ok("Rgb(255,255,255)", rgb(255, 255, 255));
    ok("rgb(007, 0, 0)", rgb(7, 0, 0));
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
fn surrounding_spaces_ignored() {
    ok("  #f80  ", rgb(255, 136, 0));
    ok(" rgb(1, 2, 3) ", rgb(1, 2, 3));
    ok("   red", rgb(255, 0, 0));
}

#[test]
fn empty() {
    err("", ErrorKind::Empty, 0);
    err("   ", ErrorKind::Empty, 3);
}

#[test]
fn hex_errors() {
    err("#ff88", ErrorKind::InvalidHexLength, 0);
    err("#ff88001", ErrorKind::InvalidHexLength, 0);
    err("#", ErrorKind::InvalidHexLength, 0);
    err("  #ab", ErrorKind::InvalidHexLength, 2);
    err("#ff880g", ErrorKind::InvalidHexDigit, 6);
    err("#f 8", ErrorKind::InvalidHexDigit, 2);
    err("#ffé", ErrorKind::InvalidHexDigit, 3);
    err("##fff", ErrorKind::InvalidHexDigit, 1);
}

#[test]
fn name_errors() {
    err("purple", ErrorKind::UnknownName, 0);
    err("  purple", ErrorKind::UnknownName, 2);
    err("re", ErrorKind::UnknownName, 0);
    err("red2", ErrorKind::TrailingCharacters, 3);
    err("red blue", ErrorKind::TrailingCharacters, 3);
    err("123", ErrorKind::UnexpectedCharacter, 0);
    err(" é", ErrorKind::UnexpectedCharacter, 1);
}

#[test]
fn rgb_errors() {
    err("rgb", ErrorKind::ExpectedOpenParen, 3);
    err("rgb (1,2,3)", ErrorKind::ExpectedOpenParen, 3);
    err("rgb[1,2,3]", ErrorKind::ExpectedOpenParen, 3);
    err("rgb(1,2,3", ErrorKind::ExpectedCloseParen, 9);
    err("rgb(1,2,3 ", ErrorKind::ExpectedCloseParen, 9);
    err("rgb(1,2,3,4)", ErrorKind::ExpectedCloseParen, 9);
    err("rgb(1,2)", ErrorKind::ExpectedComma, 7);
    err("rgb(1 2 3)", ErrorKind::ExpectedComma, 6);
    err("rgb(1,,3)", ErrorKind::ExpectedNumber, 6);
    err("rgb()", ErrorKind::ExpectedNumber, 4);
    err("rgb(-1,2,3)", ErrorKind::ExpectedNumber, 4);
    err("rgb(+1,2,3)", ErrorKind::ExpectedNumber, 4);
    err("rgb(1.5,2,3)", ErrorKind::ExpectedComma, 5);
    err("rgb(256, 0, 0)", ErrorKind::ValueOutOfRange, 4);
    err("rgb(255, 300, 0)", ErrorKind::ValueOutOfRange, 9);
    err(
        "rgb(0, 0,  99999999999999999999)",
        ErrorKind::ValueOutOfRange,
        11,
    );
    err("rgb(1,2,3)x", ErrorKind::TrailingCharacters, 10);
    err("rgb(1,2,3) )", ErrorKind::TrailingCharacters, 10);
}

#[test]
fn error_is_std_error_and_displays() {
    let e: ParseColorError = parse_color("rgb(256,0,0)").unwrap_err();
    assert_eq!(e.to_string(), "value must be between 0 and 255 at byte 4");
    let _: &dyn std::error::Error = &e;
}

#[test]
fn public_types_are_send_sync() {
    fn assert_traits<T: Send + Sync + Clone + std::fmt::Debug + 'static>() {}
    assert_traits::<ParseColorError>();
    assert_traits::<ErrorKind>();
}
